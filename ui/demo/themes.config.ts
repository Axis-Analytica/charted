import { defineConfig } from "@playwright/test";

// The theme screenshots (demo/themes.shots.ts): the real UI and core on a throwaway
// documents and state folder, like the demo recording but with no agent and no video.
// Not part of the test suite. Ports and folders can be moved so it runs beside the tests:
//   CHROMIUM_PATH=$(command -v chromium) pnpm -C ui exec playwright test -c demo/themes.config.ts
const tmp = process.env.CHARTED_THEMES_TMP ?? "/tmp/charted-themes";
const bin = `${process.env.CARGO_TARGET_DIR ?? `${process.cwd()}/../target`}/debug/charted-headless`;
const core = Number(process.env.CHARTED_THEMES_PORT ?? 7441);
const web = Number(process.env.CHARTED_THEMES_WEB_PORT ?? 1441);

export default defineConfig({
  testDir: ".",
  testMatch: /\.shots\.ts$/,
  timeout: 300_000,
  workers: 1,
  reporter: [["list"]],
  outputDir: `${tmp}/results`,
  use: {
    baseURL: `http://localhost:${web}`,
    viewport: { width: 1600, height: 1000 },
    deviceScaleFactor: 2,
    launchOptions: process.env.CHROMIUM_PATH ? { executablePath: process.env.CHROMIUM_PATH } : undefined,
  },
  webServer: [
    {
      // A home with no Omarchy theme in it, so the named themes are what shows.
      command: `rm -rf ${tmp}/docs ${tmp}/state ${tmp}/home && mkdir -p ${tmp}/docs ${tmp}/state ${tmp}/home && env HOME=${tmp}/home XDG_DOCUMENTS_DIR=${tmp}/docs ${bin} serve --port ${core} --state-dir ${tmp}/state`,
      port: core,
      cwd: "..",
      reuseExistingServer: false,
    },
    {
      command: `node node_modules/vite/bin/vite.js --port ${web} --strictPort`,
      env: { VITE_CHARTED_WS: `ws://127.0.0.1:${core}` },
      port: web,
      cwd: `${process.cwd()}`,
      reuseExistingServer: false,
    },
  ],
});
