#!/usr/bin/env node
// What the release workflow works out, in one place that runs anywhere (its tests are in
// release.test.mjs; docs/SIGNING-SETUP.md is the guide for people).
//
//   node packaging/release.mjs plan <macos|windows|linux> <overlay.json>
//       What this machine's build signs, from which secrets are there: writes the settings
//       that go to `tauri bundle --config`, and `signed=…`, `updates=…` for the workflow.
//   node packaging/release.mjs check [tag]
//       Stops a release that can't be right before anything is built.
//   node packaging/release.mjs files <folder> <version> [public key file, or none]
//       Finishes a folder of built files: gives the updater's archive a version in its
//       name, checks every update signature, and writes latest.json, the Homebrew cask,
//       the winget manifests and SHA256SUMS. With "none" it leaves updates out.
//
// `plan` and `check` never see a secret, only HAS_<name>=true.
import { createHash, createPublicKey, verify } from "node:crypto";
import { appendFileSync, existsSync, mkdirSync, readdirSync, readFileSync, renameSync, writeFileSync } from "node:fs";
import { basename, dirname, join, resolve } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";

const here = dirname(fileURLToPath(import.meta.url));
const root = join(here, "..");
const REPO = "https://github.com/Axis-Analytica/charted";

export const APPLE = ["APPLE_CERTIFICATE", "APPLE_CERTIFICATE_PASSWORD", "APPLE_SIGNING_IDENTITY", "APPLE_API_ISSUER", "APPLE_API_KEY", "APPLE_API_KEY_P8"];
export const AZURE = ["AZURE_TENANT_ID", "AZURE_CLIENT_ID", "AZURE_CLIENT_SECRET", "AZURE_SIGNING_ENDPOINT", "AZURE_SIGNING_ACCOUNT", "AZURE_SIGNING_PROFILE"];
const UPDATER = "TAURI_SIGNING_PRIVATE_KEY";

/** Whether a set of secrets is there. Part of one is a mistake, and says what is missing. */
export function complete(names, env) {
  const missing = names.filter((n) => env[`HAS_${n}`] !== "true");
  if (missing.length === names.length) return false;
  if (missing.length) throw new Error(`some signing settings are there, but not ${missing.join(", ")}`);
  return true;
}

export const publicKey = () => JSON.parse(readFileSync(join(root, "src-tauri/tauri.conf.json"), "utf8")).plugins.updater.pubkey.trim();

/** Both halves of the updater's key, or neither. */
function updates(env, pubkey) {
  const secret = env[`HAS_${UPDATER}`] === "true";
  if (secret && !pubkey) throw new Error(`${UPDATER} is there, but tauri.conf.json has no public key (plugins.updater.pubkey)`);
  return secret;
}

/** The settings a build adds to tauri.conf.json. Without secrets there are none on macOS
 * and Windows: the build is then what it is without any of this. */
export function plan(platform, env, pubkey = publicKey()) {
  const bundle = {};
  let signed = false;
  if (platform === "macos" && complete(APPLE, env)) {
    signed = true;
    // The identity itself comes from APPLE_SIGNING_IDENTITY, which Tauri puts first.
    bundle.macOS = { hardenedRuntime: true, entitlements: join(here, "macos.entitlements") };
  }
  if (platform === "windows" && complete(AZURE, env)) {
    signed = true;
    bundle.windows = { signCommand: { cmd: "pwsh", args: ["-NoProfile", "-NonInteractive", "-File", join(here, "sign-windows.ps1"), "%1"] } };
  }
  const base = platform === "linux" ? JSON.parse(readFileSync(join(here, "linux.conf.json"), "utf8")) : {};
  const own = updates(env, pubkey);
  if (own) bundle.createUpdaterArtifacts = true;
  return { signed, updates: own, config: { ...base, bundle: { ...base.bundle, ...bundle } } };
}

/** Problems that would make a wrong release, and what a right one goes without. */
export function check(env, tag, { version, uiVersion, pubkey }) {
  const problems = [];
  const notes = [];
  const attempt = (f) => {
    try {
      return f();
    } catch (e) {
      problems.push(e.message);
      return true;
    }
  };
  if (tag && tag !== `v${version}`) problems.push(`the tag is ${tag}, but Cargo.toml says ${version}`);
  if (uiVersion !== version) problems.push(`ui/package.json says ${uiVersion}, but Cargo.toml says ${version}`);
  if (!attempt(() => complete(APPLE, env))) notes.push("no Apple secrets: the Mac app is signed ad hoc, and macOS warns about it");
  if (!attempt(() => complete(AZURE, env))) notes.push("no Azure secrets: the Windows installers are unsigned, and SmartScreen warns about them");
  const own = attempt(() => updates(env, pubkey));
  if (!own && pubkey && !tag) notes.push(`${UPDATER} isn't there: this build makes no files for the updater`);
  else if (!own && pubkey) problems.push(`the app checks for updates (it has a public key), but ${UPDATER} isn't there: copies already installed could never be updated to this version`);
  else if (!own) notes.push("no updater key: this version can't update itself");
  return { problems, notes };
}

const unbase64 = (s) => Buffer.from(s.trim(), "base64").toString("utf8");

/** Checks a file against its `.sig` as the app will (minisign, over the file's BLAKE2b),
 * and that it was signed as `version`. Throws when anything is off. */
export function verifyUpdate(bytes, sig, pubkey, version) {
  const key = Buffer.from(unbase64(pubkey).split("\n")[1], "base64");
  const lines = unbase64(sig).split("\n");
  const signature = Buffer.from(lines[1], "base64");
  const comment = lines[2].replace(/^trusted comment: /, "");
  if (key.length !== 42 || signature.length !== 74) throw new Error("not a minisign key and signature");
  if (!key.subarray(2, 10).equals(signature.subarray(2, 10))) throw new Error("signed with another key than the one in tauri.conf.json");
  if (signature.subarray(0, 2).toString() !== "ED") throw new Error("an old kind of signature");
  const ed25519 = createPublicKey({ key: Buffer.concat([Buffer.from("302a300506032b6570032100", "hex"), key.subarray(10)]), format: "der", type: "spki" });
  const digest = createHash("blake2b512").update(bytes).digest();
  if (!verify(null, digest, ed25519, signature.subarray(10))) throw new Error("the signature doesn't match the file");
  if (!verify(null, Buffer.concat([signature.subarray(10), Buffer.from(comment)]), ed25519, Buffer.from(lines[3], "base64"))) throw new Error("the signature's comment was changed");
  const signed = /(?:^|\t)version:(\S+)/.exec(comment)?.[1];
  if (signed !== version) throw new Error(`signed as version ${signed ?? "(none)"}, not ${version}`);
}

/** The files of a release, by what they are for. */
export function names(version) {
  return {
    dmg: `charted_${version}_universal.dmg`,
    macUpdate: `charted_${version}_universal.app.tar.gz`,
    setup: `charted_${version}_x64-setup.exe`,
    msi: `charted_${version}_x64_en-US.msi`,
    debX64: `charted_${version}_amd64.deb`,
    debArm: `charted_${version}_arm64.deb`,
    appimageX64: `charted_${version}_amd64.AppImage`,
    appimageArm: `charted_${version}_aarch64.AppImage`,
    tarX64: `charted-${version}-x86_64.tar.gz`,
    tarArm: `charted-${version}-aarch64.tar.gz`,
  };
}

/** What each system's updater downloads. */
const PLATFORMS = {
  "darwin-aarch64": "macUpdate",
  "darwin-x86_64": "macUpdate",
  "windows-x86_64": "setup",
  "linux-x86_64": "appimageX64",
  "linux-aarch64": "appimageArm",
};

const url = (version, name) => `${REPO}/releases/download/v${version}/${name}`;
const sha256 = (path) => createHash("sha256").update(readFileSync(path)).digest("hex");

/** Fills in a template: {{version}}, {{url:setup}}, {{sha256:dmg}}, {{SHA256:setup}}. */
export function fill(template, version, dir) {
  const files = names(version);
  const file = (key) => files[key] ?? fail(`no file is called ${key}`);
  return template.replace(/\{\{(\w+)(?::(\w+))?\}\}/g, (whole, what, key) => {
    if (what === "version") return version;
    if (what === "url") return url(version, file(key));
    if (what === "sha256") return sha256(join(dir, file(key)));
    if (what === "SHA256") return sha256(join(dir, file(key))).toUpperCase();
    return fail(`nothing to put for ${whole}`);
  });
}

function fail(message) {
  throw new Error(message);
}

export function files(dir, version, pubkey = publicKey()) {
  if (!/^\d+\.\d+\.\d+(-[0-9A-Za-z.-]+)?$/.test(version)) fail(`${version} isn't a version`);
  const all = names(version);
  // Tauri names this one after the app alone.
  for (const end of ["", ".sig"]) if (existsSync(join(dir, `charted.app.tar.gz${end}`))) renameSync(join(dir, `charted.app.tar.gz${end}`), join(dir, all.macUpdate + end));
  const has = (name) => existsSync(join(dir, name));
  const needed = Object.entries(all).filter(([k]) => k !== "macUpdate" || pubkey);
  const missing = needed.map(([, name]) => name).filter((n) => !has(n));
  if (missing.length) fail(`the release has no ${missing.join(", ")}`);

  if (pubkey) {
    const platforms = {};
    for (const [platform, key] of Object.entries(PLATFORMS)) {
      const name = all[key];
      if (!has(`${name}.sig`)) fail(`${name} has no signature`);
      const signature = readFileSync(join(dir, `${name}.sig`), "utf8").trim();
      try {
        verifyUpdate(readFileSync(join(dir, name)), signature, pubkey, version);
      } catch (e) {
        fail(`${name}: ${e.message}`);
      }
      platforms[platform] = { url: url(version, name), signature };
    }
    writeFileSync(join(dir, "latest.json"), `${JSON.stringify({ version, platforms }, null, 2)}\n`);
  }

  for (const [from, to] of [
    ["homebrew", "homebrew"],
    ["winget", `winget/${version}`],
  ]) {
    mkdirSync(join(dir, "packages", to), { recursive: true });
    for (const t of readdirSync(join(here, from)).filter((f) => f.endsWith(".in"))) writeFileSync(join(dir, "packages", to, basename(t, ".in")), fill(readFileSync(join(here, from, t), "utf8"), version, dir));
  }

  // Every file people download. Signatures (.sig) are inside latest.json.
  const sums = readdirSync(dir, { withFileTypes: true })
    .filter((e) => e.isFile() && !e.name.endsWith(".sig") && e.name !== "SHA256SUMS")
    .map((e) => e.name)
    .sort();
  writeFileSync(join(dir, "SHA256SUMS"), sums.map((n) => `${sha256(join(dir, n))}  ${n}\n`).join(""));
  return [...sums, "SHA256SUMS"];
}

function main([command, ...args]) {
  if (command === "plan" && args.length === 2) {
    const p = plan(args[0], process.env);
    writeFileSync(args[1], JSON.stringify(p.config, null, 2));
    const out = `signed=${p.signed}\nupdates=${p.updates}\n`;
    if (process.env.GITHUB_OUTPUT) appendFileSync(process.env.GITHUB_OUTPUT, out);
    console.log(out.trim());
  } else if (command === "check" && args.length <= 1) {
    const version = /^version = "(.*)"/m.exec(readFileSync(join(root, "Cargo.toml"), "utf8"))[1];
    const uiVersion = JSON.parse(readFileSync(join(root, "ui/package.json"), "utf8")).version;
    const { problems, notes } = check(process.env, args[0], { version, uiVersion, pubkey: publicKey() });
    for (const n of notes) console.log(`::notice::${n}`);
    for (const p of problems) console.log(`::error::${p}`);
    if (problems.length) process.exit(1);
  } else if (command === "files" && args.length >= 2) {
    const key = args[2] === "none" ? "" : args[2] ? readFileSync(args[2], "utf8").trim() : publicKey();
    for (const n of files(resolve(args[0]), args[1], key)) console.log(n);
  } else {
    console.error("usage: release.mjs plan <macos|windows|linux> <overlay.json> | check [tag] | files <folder> <version> [public key file, or none]");
    process.exit(2);
  }
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  try {
    main(process.argv.slice(2));
  } catch (e) {
    console.log(`::error::${e.message}`);
    process.exit(1);
  }
}
