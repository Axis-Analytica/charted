// The core and the UI in an ordinary browser, for the agent trial's scripts.
import { spawn } from "node:child_process";

export const bin = process.env.CHARTED_BIN ?? `${process.env.CARGO_TARGET_DIR ?? "../target"}/debug/charted-headless`;

export function serve({ core, web, state, env }) {
  const servers = [
    spawn(bin, ["serve", "--port", String(core), "--state-dir", state], { env, stdio: "ignore" }),
    spawn(process.execPath, ["node_modules/vite/bin/vite.js", "--port", String(web), "--strictPort"], { env: { ...env, VITE_CHARTED_WS: `ws://127.0.0.1:${core}` }, stdio: "ignore" }),
  ];
  const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
  const call = (method, params) =>
    new Promise((resolve, reject) => {
      const ws = new WebSocket(`ws://127.0.0.1:${core}/?token=`);
      ws.onerror = () => reject(new Error("no connection to the core"));
      ws.onopen = () => ws.send(JSON.stringify({ id: 1, method, params }));
      ws.onmessage = (ev) => {
        if (typeof ev.data !== "string") return;
        const m = JSON.parse(ev.data);
        if (m.id !== 1) return;
        ws.close();
        if ("err" in m) reject(new Error(JSON.stringify(m.err)));
        else resolve(m.ok);
      };
    });
  const ready = async () => {
    for (let i = 0; ; i++) {
      try {
        await call("rpc", { type: "state" });
        await fetch(`http://localhost:${web}/`);
        return;
      } catch (e) {
        if (i > 120) throw e;
        await sleep(500);
      }
    }
  };
  return { call, sleep, ready, stop: () => servers.forEach((s) => s.kill()) };
}
