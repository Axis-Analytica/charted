//! A development server exposing `App::handle` over a WebSocket on 127.0.0.1, so the UI
//! can run in an ordinary browser (Playwright end-to-end tests, screenshots). It speaks
//! the protocol of ui/src/bridge/ws.ts: JSON text frames `{id, method, params}` answered
//! with `{id, ok}` or `{id, err}`; data replies are binary frames carrying an 8-byte
//! little-endian request id followed by Arrow IPC bytes.

use charted_agent::host::{AgentRequest, Push};
use charted_core::env::EnvSnapshot;
use charted_core::env::watch::EnvPaths;
use charted_core::updates::UpdateRequest;
use charted_core::{ApiError, App, Request};
use serde_json::{Value, json};
use std::net::TcpListener;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use tungstenite::Message;
use tungstenite::handshake::server::{Request as HsRequest, Response as HsResponse};

fn lock(app: &Mutex<App>) -> std::sync::MutexGuard<'_, App> {
    app.lock().unwrap_or_else(|p| p.into_inner())
}

/// The desktop's settings. It asks other programs, and a connection waits for them.
fn desktop(paths: &EnvPaths) -> Value {
    let start = std::time::Instant::now();
    let now = serde_json::to_value(EnvSnapshot::read(paths)).unwrap();
    if start.elapsed().as_secs() >= 2 {
        eprintln!("reading the desktop took {:?}", start.elapsed());
    }
    now
}

/// The kind of an `rpc` request.
fn msg_type(msg: &str) -> String {
    serde_json::from_str::<Value>(msg)
        .ok()
        .and_then(|m| Some(m["params"]["type"].as_str()?.to_string()))
        .unwrap_or_default()
}

pub fn serve(port: u16, token: &str, state_dir: Option<PathBuf>) -> std::io::Result<()> {
    let listener = TcpListener::bind(("127.0.0.1", port))?;
    let state_dir = state_dir.unwrap_or_else(|| {
        std::env::temp_dir().join(format!("charted-dev-{}", std::process::id()))
    });
    let app = Arc::new(Mutex::new(App::new(state_dir)));
    // What the agent changes, and its progress, go to every window.
    let windows: Arc<Mutex<Vec<std::sync::mpsc::Sender<Message>>>> = Default::default();
    let host = {
        let windows = windows.clone();
        charted_agent::host::Host::start(app.clone(), move |push| {
            let (event, payload) = match push {
                Push::State(s) => ("state", serde_json::to_value(s).unwrap()),
                Push::Agent(a) => ("agent", serde_json::to_value(a).unwrap()),
            };
            let text = json!({ "event": event, "payload": payload }).to_string();
            windows
                .lock()
                .unwrap_or_else(|p| p.into_inner())
                .retain(|tx| tx.send(Message::Text(text.clone().into())).is_ok());
        })?
    };
    // Updates follow a script (`CHARTED_DEV_UPDATES`, a file); without one there are none.
    let updates = {
        let windows = windows.clone();
        let state_dir = lock(&app).state_dir().to_path_buf();
        let core = app.clone();
        let feed = charted_core::updates::ScriptedFeed {
            file: std::env::var_os("CHARTED_DEV_UPDATES")
                .map(PathBuf::from)
                .unwrap_or_default(),
            dirty: Box::new(move || lock(&core).is_dirty()),
        };
        Arc::new(charted_core::updates::Updates::new(
            Arc::new(feed),
            &state_dir,
            move |status| {
                let text = json!({ "event": "updates", "payload": status }).to_string();
                windows
                    .lock()
                    .unwrap_or_else(|p| p.into_inner())
                    .retain(|tx| tx.send(Message::Text(text.clone().into())).is_ok());
            },
        ))
    };
    eprintln!("charted dev server on ws://127.0.0.1:{port}");
    for stream in listener.incoming() {
        let stream = stream?;
        let app = app.clone();
        let host = host.clone();
        let windows = windows.clone();
        let updates = updates.clone();
        let token = token.to_string();
        std::thread::spawn(move || {
            // The handshake callback's error type is fixed by tungstenite.
            #[allow(clippy::result_large_err)]
            let check = |req: &HsRequest, resp: HsResponse| {
                let ok = req
                    .uri()
                    .query()
                    .unwrap_or("")
                    .split('&')
                    .any(|kv| kv == format!("token={token}"));
                if ok || token.is_empty() {
                    Ok(resp)
                } else {
                    let mut r = tungstenite::handshake::server::ErrorResponse::new(Some(
                        "invalid token".into(),
                    ));
                    *r.status_mut() = tungstenite::http::StatusCode::FORBIDDEN;
                    Err(r)
                }
            };
            let mut ws = match tungstenite::accept_hdr(stream, check) {
                Ok(ws) => ws,
                Err(e) => return eprintln!("a window couldn't connect: {e}"),
            };
            let paths = EnvPaths::from_env();
            // Short read timeouts let one thread both read requests and send replies:
            // data requests run on their own threads (as in the app, where they run in
            // parallel and a newer one can cancel an older one), and desktop theme
            // changes are pushed as `env` events.
            let _ = ws
                .get_ref()
                .set_read_timeout(Some(std::time::Duration::from_millis(20)));
            let (tx, rx) = std::sync::mpsc::channel::<Message>();
            windows
                .lock()
                .unwrap_or_else(|p| p.into_inner())
                .push(tx.clone());
            let mut env_seen = desktop(&paths);
            let mut env_checked = std::time::Instant::now();
            'conn: loop {
                while let Ok(m) = rx.try_recv() {
                    if ws.send(m).is_err() {
                        break 'conn;
                    }
                }
                if env_checked.elapsed() > std::time::Duration::from_millis(400) {
                    env_checked = std::time::Instant::now();
                    let now = desktop(&paths);
                    if now != env_seen {
                        env_seen = now.clone();
                        let event = json!({ "event": "env", "payload": now });
                        if ws.send(Message::Text(event.to_string().into())).is_err() {
                            break;
                        }
                    }
                }
                let msg = match ws.read() {
                    Ok(Message::Text(t)) => t,
                    Ok(Message::Close(_)) => break,
                    Err(tungstenite::Error::Io(e))
                        if matches!(
                            e.kind(),
                            std::io::ErrorKind::WouldBlock
                                | std::io::ErrorKind::TimedOut
                                // Linux: a signal came while it waited. Nothing is wrong.
                                | std::io::ErrorKind::Interrupted
                        )
                        // Windows can say this (ERROR_IO_PENDING) of a wait that ran out.
                        || cfg!(windows) && e.raw_os_error() == Some(997) =>
                    {
                        continue;
                    }
                    Err(tungstenite::Error::ConnectionClosed) => break,
                    Err(e) => {
                        eprintln!("a window's connection broke: {e}");
                        break;
                    }
                    Ok(_) => continue,
                };
                let Ok(req) = serde_json::from_str::<Value>(&msg) else {
                    continue;
                };
                let id = req["id"].as_u64().unwrap_or(0);
                let params = req["params"].clone();
                let lock = || app.lock().unwrap_or_else(|p| p.into_inner());
                let error = |id: u64, e: ApiError| {
                    Message::Text(json!({ "id": id, "err": e }).to_string().into())
                };
                let reply = match req["method"].as_str().unwrap_or("") {
                    "rpc" => match serde_json::from_value::<Request>(params) {
                        Ok(r) => {
                            let (what, waits) = (msg_type(&msg), r.waits());
                            let core = app.clone();
                            let handle = move || {
                                let start = std::time::Instant::now();
                                let done = charted_core::api::handle(&core, r)
                                    .map(|s| serde_json::to_value(s).unwrap());
                                // A test that gives up on a click leaves its reason in the log.
                                if start.elapsed().as_secs() >= 2 {
                                    eprintln!("a {what} request took {:?}", start.elapsed());
                                }
                                done
                            };
                            // As in the app, others are answered while this one works on
                            // the disk.
                            if waits {
                                let tx = tx.clone();
                                std::thread::spawn(move || {
                                    let _ = tx.send(match handle() {
                                        Ok(v) => Message::Text(
                                            json!({ "id": id, "ok": v }).to_string().into(),
                                        ),
                                        Err(e) => error(id, e),
                                    });
                                });
                                continue;
                            }
                            handle()
                        }
                        Err(e) => Err(ApiError {
                            code: "invalid".into(),
                            message: e.to_string(),
                            detail: None,
                        }),
                    },
                    "data" => {
                        let job = serde_json::from_value(params)
                            .map_err(|e| ApiError {
                                code: "invalid".into(),
                                message: e.to_string(),
                                detail: None,
                            })
                            .and_then(|r| lock().data_job(r));
                        match job {
                            Ok(job) => {
                                let tx = tx.clone();
                                std::thread::spawn(move || {
                                    let m = match job.run() {
                                        Ok(bytes) => {
                                            let mut frame = id.to_le_bytes().to_vec();
                                            frame.extend_from_slice(&bytes);
                                            Message::Binary(frame.into())
                                        }
                                        Err(e) => error(id, e),
                                    };
                                    let _ = tx.send(m);
                                });
                                continue;
                            }
                            Err(e) => Err(e),
                        }
                    }
                    "agent" => match serde_json::from_value::<AgentRequest>(params) {
                        Ok(r) => host
                            .handle(r)
                            .map(|s| serde_json::to_value(s).unwrap())
                            .map_err(charted_agent::host::api_error),
                        Err(e) => Err(ApiError {
                            code: "invalid".into(),
                            message: e.to_string(),
                            detail: None,
                        }),
                    },
                    "updates" => match serde_json::from_value::<UpdateRequest>(params) {
                        Ok(r) => {
                            let (tx, updates) = (tx.clone(), updates.clone());
                            std::thread::spawn(move || {
                                // A window that starts stands in for the app's timer.
                                if r == UpdateRequest::Status {
                                    updates.tick();
                                }
                                let _ = tx.send(match updates.handle(r) {
                                    Ok(v) => Message::Text(
                                        json!({ "id": id, "ok": v }).to_string().into(),
                                    ),
                                    Err(e) => error(id, e),
                                });
                            });
                            continue;
                        }
                        Err(e) => Err(ApiError {
                            code: "invalid".into(),
                            message: e.to_string(),
                            detail: None,
                        }),
                    },
                    "env" => Ok(desktop(&paths)),
                    "pick" => Ok(std::env::var("CHARTED_PICK_RESULT")
                        .map(Value::String)
                        .unwrap_or(Value::Null)),
                    "quit" => Ok(Value::Null),
                    other => Err(ApiError {
                        code: "invalid".into(),
                        message: format!("unknown method {other}"),
                        detail: None,
                    }),
                };
                let out = match reply {
                    Ok(v) => Message::Text(json!({ "id": id, "ok": v }).to_string().into()),
                    Err(e) => error(id, e),
                };
                if ws.send(out).is_err() {
                    break;
                }
            }
        });
    }
    Ok(())
}
