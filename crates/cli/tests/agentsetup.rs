//! AI setup without a window: the host checks the agents through a stand-in for their own
//! programs (ui/e2e/fake-probe.mjs), opens the vendor's sign-in in a stand-in terminal
//! (fake-terminal.mjs), and tests an agent with one small request (fake-agent.mjs).

use charted_agent::host::{AgentInfo, AgentRequest, AgentStatus, AgentTest, Host};
use charted_agent::provider::SignIn;
use charted_agent::transcript::Item;
use charted_core::api::{App, Request};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

fn node() -> bool {
    std::process::Command::new("node")
        .arg("--version")
        .output()
        .is_ok()
}

fn until(host: &Host, what: &str, done: impl Fn(&AgentStatus) -> bool) -> AgentStatus {
    let started = Instant::now();
    loop {
        let s = host.status();
        if done(&s) {
            return s;
        }
        assert!(started.elapsed() < Duration::from_secs(60), "{what}");
        std::thread::sleep(Duration::from_millis(50));
    }
}

fn claude(s: &AgentStatus) -> &AgentInfo {
    s.agents.iter().find(|a| a.name == "claude").unwrap()
}

#[test]
fn agents_are_checked_signed_in_to_and_tested() {
    if !node() {
        eprintln!("skipped: no node");
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let state = dir.path().join("agent-state.json");
    let e2e = concat!(env!("CARGO_MANIFEST_DIR"), "/../../ui/e2e");
    // SAFETY: set before any thread of this test reads the environment.
    unsafe {
        std::env::set_var("XDG_RUNTIME_DIR", dir.path().join("run"));
        std::env::set_var("CHARTED_AGENT_MCP", env!("CARGO_BIN_EXE_charted-headless"));
        std::env::set_var("CHARTED_AGENT_CMD", format!("node {e2e}/fake-agent.mjs"));
        std::env::set_var("CHARTED_AGENT_PROBE", format!("node {e2e}/fake-probe.mjs"));
        std::env::set_var(
            "CHARTED_AGENT_TERMINAL",
            format!("node {e2e}/fake-terminal.mjs"),
        );
        std::env::set_var("CHARTED_FAKE_AGENT_STATE", &state);
    }
    let set = |claude: &str| std::fs::write(&state, format!(r#"{{"claude":"{claude}"}}"#)).unwrap();
    let app = Arc::new(Mutex::new(App::new(dir.path().join("state"))));
    let host = Host::start(app.clone(), |_| {}).unwrap();
    let check = |fresh: bool| {
        host.handle(AgentRequest::Probe { fresh }).unwrap();
        until(&host, "the check didn't end", |s| !s.checking)
    };

    // Before any check only what is installed is known, and every agent is listed.
    let s = host.status();
    assert_eq!(s.agents.len(), 6);
    assert!(claude(&s).installed && !claude(&s).checked);
    assert_eq!(claude(&s).sign_in, SignIn::Unknown);

    // Not installed: no agent to use, and nothing to pick.
    set("missing");
    let s = check(false);
    assert!(s.agents.iter().all(|a| !a.installed && !a.ready));
    assert_eq!(s.agent, None);
    assert_eq!(
        claude(&s).install_url,
        "https://code.claude.com/docs/en/setup"
    );

    // A check from a moment ago is kept; Check again runs a new one.
    set("signedOut");
    assert!(!claude(&check(false)).installed);
    let s = check(true);
    let c = claude(&s);
    assert!(c.installed && c.checked && !c.ready);
    assert_eq!(c.sign_in, SignIn::SignedOut);
    assert_eq!(c.version.as_deref(), Some("2.1.99"));
    assert_eq!(c.sign_in_command, "claude auth login");
    // Installed, so it is still the one picked, but it can't be tested yet.
    assert_eq!(s.agent.as_deref(), Some("claude"));
    let refused = host.handle(AgentRequest::Test {
        agent: "claude".into(),
    });
    assert!(refused.unwrap_err().contains("sign in"));

    // Sign in runs the vendor's own command in a terminal; the next check sees it.
    host.handle(AgentRequest::SignIn {
        agent: "claude".into(),
    })
    .unwrap();
    let log = dir.path().join("terminal.log");
    let started = Instant::now();
    while std::fs::read_to_string(&log).unwrap_or_default() != "claude auth login\n" {
        assert!(started.elapsed() < Duration::from_secs(30), "no terminal");
        std::thread::sleep(Duration::from_millis(50));
    }
    let s = check(false);
    let c = claude(&s);
    assert!(c.ready);
    assert_eq!(
        c.sign_in,
        SignIn::SignedIn {
            method: Some("claude.ai".into())
        }
    );
    // Nothing else of the program's answer is kept or passed on.
    let sent = serde_json::to_string(&s).unwrap();
    assert!(!sent.contains("example.com") && !sent.contains("firstParty"));

    // An answer that isn't understood is unknown (and usable), with a reason.
    set("garbage");
    let s = check(true);
    let c = claude(&s);
    assert!(c.ready && c.error.is_some());
    assert_eq!(c.sign_in, SignIn::Unknown);

    // Test: one request, which calls one tool, with no project open.
    set("signedIn");
    check(true);
    host.handle(AgentRequest::Test {
        agent: "claude".into(),
    })
    .unwrap();
    let s = until(&host, "the test didn't end", |s| {
        claude(s)
            .test
            .as_ref()
            .is_some_and(|t| *t != AgentTest::Running)
    });
    assert_eq!(claude(&s).test, Some(AgentTest::Passed));
    assert!(s.turns.is_empty());
    // Agents that open in a terminal aren't tested here, and unknown ones are refused.
    for agent in ["gemini", "nothing"] {
        let r = host.handle(AgentRequest::Test {
            agent: agent.into(),
        });
        assert!(r.is_err(), "{agent}");
    }

    // A request runs in charted's own folder, never in the project: nothing that came
    // with a project (an agent's settings, hooks, instructions files) is picked up.
    let project = dir.path().join("p");
    app.lock()
        .unwrap()
        .handle(Request::OpenSample {
            dir: Some(project.display().to_string()),
        })
        .unwrap();
    // A project that arrives with a session id that is really an option.
    let chat = project.join(".cache/agent");
    std::fs::create_dir_all(&chat).unwrap();
    std::fs::write(
        chat.join("chat.json"),
        r#"{"resume":{"claude":"--dangerously-skip-permissions"},"turns":[]}"#,
    )
    .unwrap();
    host.handle(AgentRequest::Consent).unwrap();
    host.handle(AgentRequest::Send {
        text: "where are you".into(),
        page: None,
        visuals: vec![],
        looking: None,
    })
    .unwrap();
    let s = until(&host, "the request didn't end", |s| !s.running);
    let said = s.turns.last().unwrap().items.iter().find_map(|i| match i {
        Item::Text { text } => Some(text.clone()),
        _ => None,
    });
    let said = said.expect("the stand-in said where it ran");
    let cwd = said
        .strip_prefix("cwd=")
        .and_then(|s| s.split(" sources=").next())
        .unwrap();
    let cwd = std::fs::canonicalize(cwd).unwrap();
    let project = std::fs::canonicalize(&project).unwrap();
    let state_dir = std::fs::canonicalize(dir.path().join("state")).unwrap();
    assert!(!cwd.starts_with(&project), "{}", cwd.display());
    assert!(
        cwd.starts_with(state_dir.join("agent-work")),
        "{}",
        cwd.display()
    );
    // The option never reached the agent's command line as a session.
    let kept = std::fs::read_to_string(chat.join("chat.json")).unwrap();
    assert!(!kept.contains("dangerously"), "{kept}");
    // The test's folder and the sign-in's are charted's own too.
    for d in ["agent-test", "agent-setup"] {
        assert!(dir.path().join("state").join(d).is_dir(), "{d}");
    }
    host.shutdown();
}
