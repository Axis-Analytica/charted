#!/usr/bin/env node
// Checks the README, the docs and the website: every internal link and anchor leads
// somewhere, the site loads nothing from outside, the notice about Power BI is the same
// everywhere, and nothing says what charted must not claim. `--external` lists the
// outside addresses, for checking by hand; this never uses the network.
import { existsSync, readFileSync, readdirSync, statSync } from "node:fs";
import { dirname, join, relative, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const root = join(dirname(fileURLToPath(import.meta.url)), "..");
const REPO = "https://github.com/Axis-Analytica/charted";
const NOTICE = "charted works with Power BI project files. It is not affiliated with or endorsed by Microsoft. Power BI is a trademark of Microsoft.";
const problems = [];
const external = new Set();
const read = (p) => readFileSync(join(root, p), "utf8").replace(/\r\n/g, "\n");
const under = (dir, ext) => readdirSync(join(root, dir), { recursive: true, encoding: "utf8" }).map((f) => join(dir, f).replaceAll("\\", "/")).filter((f) => f.endsWith(ext));

const site = under("site/public", ".html");
const docs = ["README.md", "CONTRIBUTING.md", "SECURITY.md", "CHANGELOG.md", "conformance/README.md", "site/README.md", ...under("docs", ".md")];

/** The anchors of a page: ids in HTML, GitHub's names for headings in markdown. */
const anchors = new Map();
function anchorsOf(file) {
  if (anchors.has(file)) return anchors.get(file);
  const text = read(file);
  const ids = new Set([...text.matchAll(/\sid="([^"]+)"/g)].map((m) => m[1]));
  if (file.endsWith(".md")) {
    const seen = new Map();
    for (const [, h] of text.replace(/^```[\s\S]*?^```/gm, "").matchAll(/^#{1,6} (.+)$/gm)) {
      const slug = h.replace(/\[([^\]]+)\]\([^)]+\)/g, "$1").toLowerCase().replace(/[^\p{L}\p{N}\s_-]/gu, "").trim().replace(/\s/g, "-");
      const n = seen.get(slug) ?? 0;
      seen.set(slug, n + 1);
      ids.add(n ? `${slug}-${n}` : slug);
    }
  }
  anchors.set(file, ids);
  return ids;
}
function check(from, to, bounds = root) {
  // A link to a file of this repo on GitHub is checked against the checkout.
  const mine = to.startsWith(`${REPO}/blob/main/`);
  if (/^[a-z]+:/i.test(to) && !mine) {
    if (!to.startsWith("https://")) problems.push(`${from}: ${to} is not https`);
    return external.add(to);
  }
  const [path, hash] = (mine ? to.slice(`${REPO}/blob/main/`.length) : to).split("#");
  const target = mine ? join(root, path) : path ? resolve(root, dirname(from), decodeURI(path)) : join(root, from);
  if (!mine && relative(bounds, target).startsWith("..")) return problems.push(`${from}: ${to} leaves its folder`);
  if (!existsSync(target)) return problems.push(`${from}: ${to} doesn't exist`);
  if (hash && statSync(target).isFile() && !anchorsOf(relative(root, target)).has(decodeURIComponent(hash))) problems.push(`${from}: ${to} has no such heading`);
}

for (const f of docs) {
  const text = read(f).replace(/^```[\s\S]*?^```/gm, "").replace(/`[^`\n]*`/g, "``");
  for (const m of text.matchAll(/\]\(<?([^)\s>]+)>?(?:\s+"[^"]*")?\)/g)) check(f, m[1]);
  for (const m of text.matchAll(/^\[[^\]]+\]: (\S+)/gm)) check(f, m[1]);
  for (const m of text.matchAll(/\s(?:src|srcset|href)="([^"]+)"/g)) check(f, m[1]);
}
for (const f of site) {
  const text = read(f);
  for (const m of text.matchAll(/\shref="([^"]+)"/g)) check(f, m[1].replaceAll("&amp;", "&"), join(root, "site/public"));
  for (const m of text.matchAll(/\s(?:src|srcset)="([^"]+)"/g)) {
    if (/^(\w+:|\/\/)/.test(m[1])) problems.push(`${f}: loads ${m[1]} from outside`);
    else check(f, m[1], join(root, "site/public"));
  }
  if (/<script|<iframe|\son\w+=/.test(text)) problems.push(`${f}: has a script or a frame`);
  if ((text.match(/<h1[ >]/g) ?? []).length !== 1) problems.push(`${f}: needs one h1`);
  for (const m of text.matchAll(/<img\b[^>]*>/g)) if (!/\salt="[^"]+"/.test(m[0])) problems.push(`${f}: a picture without a description`);
}
// The one thing the styles may load is a font that lies beside them.
for (const m of read("site/public/style.css").matchAll(/@import.*|url\(["']?([^"')]*)["']?\)/g)) {
  if (!/^fonts\/[\w-]+\.woff2$/.test(m[1] ?? "")) problems.push(`site/public/style.css: loads ${m[1] ?? m[0]}`);
  else check("site/public/style.css", m[1], join(root, "site/public"));
}

// The notice: word for word in the README, on each page and in the app, with its translations.
for (const f of ["README.md", "ui/src/app/About.tsx", ...site]) if (!read(f).replace(/\s+/g, " ").includes(NOTICE)) problems.push(`${f}: the notice about Power BI is missing or worded differently`);
for (const f of ["i18n/da.json", "i18n/ar.json"]) if (!JSON.parse(read(f))[NOTICE]) problems.push(`${f}: the notice about Power BI is not translated`);

// What the public pages must not say (LAUNCH-PLAN.md, "Do not claim").
const FORBIDDEN = [
  [/power bi( desktop)? for (the )?(mac|linux)/i, "no such product"],
  [/(full|fully|100%|complete(ly)?|perfect(ly)?)[ -]compatib/i, "compatibility is partial"],
  [/\b(the )?only (way|app|tool|editor|native)\b/i, "not known to be true"],
  [/sign in with claude/i, "sign-in is the vendor's own"],
  [/(?<!not affiliated with or )(?<!nor )endorsed by microsoft|official(ly)? (microsoft|support)|certified|microsoft[- ]approved/i, "no endorsement"],
  [/drop-in|seamless|effortless|blazing|revolution|game.chang|world.class/i, "hype"],
  [/spctl|xattr|disable (gatekeeper|smartscreen)|turn off (gatekeeper|smartscreen|smart app)|quarantine/i, "never tell people to switch protection off"],
  [/\b(opus|sonnet|haiku|gpt-?\d)\b/i, "no model names"],
  [/\u2014/, "an em-dash"],
];
for (const f of ["README.md", "docs/demos/launch-video.md", "site/README.md", ...under("site/pages", ".html"), ...site]) {
  read(f).split("\n").forEach((line, i) => {
    for (const [re, why] of FORBIDDEN) if (re.test(line)) problems.push(`${f}:${i + 1}: "${re.exec(line)[0]}" (${why})`);
  });
}

if (process.argv.includes("--external")) console.log([...external].sort().join("\n"));
if (problems.length) {
  console.error(`site/check.mjs: ${problems.length} problem(s)\n  ${problems.join("\n  ")}`);
  process.exit(1);
}
console.log(`links: ${docs.length} documents and ${site.length} pages, ${external.size} outside addresses not checked`);
