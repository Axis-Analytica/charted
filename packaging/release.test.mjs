// node --test packaging/release.test.mjs
// Offline: the signatures are the updater tests' (src-tauri/fixtures/updates), made with a
// key that was thrown away.
import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { createHash } from "node:crypto";
import { copyFileSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { test } from "node:test";
import { fileURLToPath } from "node:url";
import { APPLE, AZURE, check, complete, files, names, plan, verifyUpdate } from "./release.mjs";

const root = fileURLToPath(new URL("..", import.meta.url));
const fixture = (n) => join(root, "src-tauri/fixtures/updates", n);
const text = (n) => readFileSync(fixture(n), "utf8").trim();
const KEY = text("throwaway.pub");
const all = (names) => Object.fromEntries(names.map((n) => [`HAS_${n}`, "true"]));
const UPDATER = { HAS_TAURI_SIGNING_PRIVATE_KEY: "true" };

test("without secrets the Mac and Windows builds are left as they are", () => {
  for (const os of ["macos", "windows"]) assert.deepEqual(plan(os, {}, ""), { signed: false, updates: false, config: { bundle: {} } });
  // An unset secret arrives as an empty text or "false", never as nothing.
  assert.equal(plan("macos", Object.fromEntries(APPLE.map((n) => [`HAS_${n}`, "false"])), "").signed, false);
  assert.equal(plan("linux", {}, "").config.bundle.createUpdaterArtifacts, undefined);
  assert.deepEqual(plan("linux", {}, "").config.bundle.targets, ["deb", "appimage"]);
});

test("with them each system signs its own", () => {
  const mac = plan("macos", { ...all(APPLE), ...UPDATER }, KEY);
  assert.equal(mac.signed && mac.updates, true);
  assert.equal(mac.config.bundle.macOS.hardenedRuntime, true);
  assert.equal(mac.config.bundle.createUpdaterArtifacts, true);
  const windows = plan("windows", all(AZURE), "");
  assert.equal(windows.config.bundle.windows.signCommand.args.at(-1), "%1");
  assert.equal(windows.config.bundle.createUpdaterArtifacts, undefined);
  assert.equal(plan("windows", all(APPLE), "").signed, false);
});

test("half a set of secrets stops the build and names the rest", () => {
  assert.throws(() => complete(APPLE, all(APPLE.slice(1))), /not APPLE_CERTIFICATE$/);
  assert.throws(() => plan("windows", all(AZURE.slice(0, 5)), ""), /AZURE_SIGNING_PROFILE/);
  assert.throws(() => plan("linux", UPDATER, ""), /no public key/);
});

test("a release that can't be right is stopped", () => {
  const at = { version: "1.8.0", uiVersion: "1.8.0", pubkey: "" };
  assert.deepEqual(check({}, "v1.8.0", at).problems, []);
  assert.equal(check({}, "v1.8.0", at).notes.length, 3, "and says what it goes without");
  assert.match(check({}, "v1.8.1", at).problems[0], /tag is v1.8.1/);
  assert.match(check({}, undefined, { ...at, uiVersion: "1.7.0" }).problems[0], /ui\/package.json/);
  assert.match(check({}, "v1.8.0", { ...at, pubkey: KEY }).problems[0], /could never be updated/);
  assert.deepEqual(check({}, undefined, { ...at, pubkey: KEY }).problems, [], "a build to try releases nothing");
  assert.match(check(UPDATER, "v1.8.0", at).problems[0], /no public key/);
  assert.deepEqual(check({ ...all([...APPLE, ...AZURE]), ...UPDATER }, "v1.8.0", { ...at, pubkey: KEY }), { problems: [], notes: [] });
});

test("signatures are checked as the app checks them", () => {
  const bytes = readFileSync(fixture("charted.app.tar.gz"));
  const sig = text("charted.app.tar.gz.sig");
  verifyUpdate(bytes, sig, KEY, "99.0.0");
  assert.throws(() => verifyUpdate(Buffer.concat([bytes, Buffer.from("x")]), sig, KEY, "99.0.0"), /doesn't match/);
  assert.throws(() => verifyUpdate(bytes, sig, KEY, "1.8.0"), /signed as version 99.0.0/);
  assert.throws(() => verifyUpdate(bytes, text("no-version.sig"), KEY, "99.0.0"), /\(none\)/);
  const comment = Buffer.from(Buffer.from(sig, "base64").toString().replace("version:99.0.0", "version:98.0.0")).toString("base64");
  assert.throws(() => verifyUpdate(bytes, comment, KEY, "98.0.0"), /comment was changed/);
  const other = Buffer.from(KEY, "base64").toString().split("\n");
  const raw = Buffer.from(other[1], "base64");
  raw[3] ^= 1;
  assert.throws(() => verifyUpdate(bytes, sig, Buffer.from(`${other[0]}\n${raw.toString("base64")}\n`).toString("base64"), "99.0.0"), /another key/);
});

/** A folder as the workflow's builds leave it. */
function built(t, version = "99.0.0") {
  const dir = mkdtempSync(join(tmpdir(), "charted-release-"));
  t.after(() => rmSync(dir, { recursive: true, force: true }));
  const n = names(version);
  for (const name of Object.values(n)) writeFileSync(join(dir, name), name);
  rmSync(join(dir, n.macUpdate));
  // Any signed bytes do for the other systems' files.
  for (const name of ["charted.app.tar.gz", n.setup, n.appimageX64, n.appimageArm]) {
    copyFileSync(fixture("charted.app.tar.gz"), join(dir, name));
    copyFileSync(fixture("charted.app.tar.gz.sig"), join(dir, `${name}.sig`));
  }
  return dir;
}
const has = (cmd) => {
  try {
    execFileSync(cmd, ["--version"], { stdio: "ignore" });
    return true;
  } catch {
    return false;
  }
};

test("a release's files are finished", (t) => {
  const dir = built(t);
  const read = (f) => readFileSync(join(dir, f), "utf8");
  const out = files(dir, "99.0.0", KEY);
  const n = names("99.0.0");
  assert.ok(out.includes("latest.json") && out.includes(n.macUpdate) && !out.some((f) => f.endsWith(".sig")));

  const latest = JSON.parse(read("latest.json"));
  assert.equal(latest.version, "99.0.0");
  assert.deepEqual(Object.keys(latest.platforms).sort(), ["darwin-aarch64", "darwin-x86_64", "linux-aarch64", "linux-x86_64", "windows-x86_64"]);
  for (const p of Object.values(latest.platforms)) {
    assert.match(p.url, /^https:\/\/github\.com\/Axis-Analytica\/charted\/releases\/download\/v99\.0\.0\/charted_99\.0\.0_/);
    assert.ok(out.includes(p.url.split("/").at(-1)), "it is in the release");
  }

  // Every file in the list, and nothing wrong in it.
  const sums = read("SHA256SUMS").trim().split("\n").map((l) => l.split("  "));
  assert.deepEqual(sums.map(([, f]) => f), out.slice(0, -1));
  for (const [sum, f] of sums) assert.equal(sum, createHash("sha256").update(readFileSync(join(dir, f))).digest("hex"));

  const cask = read("packages/homebrew/charted.rb");
  assert.match(cask, /version "99\.0\.0"/);
  assert.ok(cask.includes(`sha256 "${sums.find(([, f]) => f === n.dmg)[0]}"`));
  if (has("ruby")) execFileSync("ruby", ["-c", join(dir, "packages/homebrew/charted.rb")]);

  const winget = "packages/winget/99.0.0/AxisAnalytica.charted";
  const installer = read(`${winget}.installer.yaml`);
  assert.match(installer, /InstallerUrl: https:\/\/github\.com\/.*\/v99\.0\.0\/charted_99\.0\.0_x64-setup\.exe\n/);
  assert.match(installer, /InstallerSha256: [0-9A-F]{64}\n/);
  assert.match(installer, /Custom: \/INSTALLEDBY=winget\n/);
  for (const f of [`${winget}.yaml`, `${winget}.installer.yaml`, `${winget}.locale.en-US.yaml`]) {
    assert.match(read(f), /^PackageIdentifier: AxisAnalytica\.charted\nPackageVersion: 99\.0\.0$/m);
    assert.doesNotMatch(read(f), /\{\{|\t/);
  }
  assert.doesNotMatch(cask, /\{\{/);
});

test("without an updater key there is no latest.json", (t) => {
  const dir = built(t);
  assert.ok(!files(dir, "99.0.0", "").includes("latest.json"));
});

test("a missing file or a wrong signature stops the release", (t) => {
  const n = names("99.0.0");
  let dir = built(t);
  rmSync(join(dir, n.debArm));
  assert.throws(() => files(dir, "99.0.0", KEY), /no charted_99\.0\.0_arm64\.deb/);
  dir = built(t);
  rmSync(join(dir, `${n.setup}.sig`));
  assert.throws(() => files(dir, "99.0.0", KEY), /setup\.exe has no signature/);
  dir = built(t);
  writeFileSync(join(dir, n.appimageX64), "changed after signing");
  assert.throws(() => files(dir, "99.0.0", KEY), /amd64\.AppImage: the signature doesn't match/);
  assert.throws(() => files(dir, "v99", KEY), /isn't a version/);
});

test("what the templates and the app say about each other holds", () => {
  const app = readFileSync(join(root, "crates/core/src/updates.rs"), "utf8");
  const dialog = readFileSync(join(root, "ui/src/app/Updates.tsx"), "utf8");
  const hooks = readFileSync(join(root, "src-tauri/windows/hooks.nsh"), "utf8");
  const file = /INSTALLED_BY: &str = "(.*)"/.exec(app)[1];
  assert.ok(hooks.includes(`$INSTDIR\\${file}`));
  assert.ok(hooks.includes('"/INSTALLEDBY="'));
  assert.ok(dialog.includes("winget upgrade AxisAnalytica.charted"));
  assert.ok(dialog.includes("brew upgrade --cask charted"));
});
