#!/usr/bin/env node
// Builds the website: site/pages/*.html in the frame below, with the tables made from the
// repo's own sources, into site/public/. Plain Node, no packages.
//
//   node site/build.mjs                         write site/public/
//   node site/build.mjs --check                 fail if site/public/ is not what the sources give
//   node site/build.mjs --as 1.8.0 --out <dir>  preview the pages as if 1.8.0 were released
//
// In a page: {{name}} is a value or a table from `values`; {{picture name | description}} is
// a picture of site/public/img/ in light and dark; {{next}} marks a feature that is
// not in a release yet; {{#unreleased}}…{{/unreleased}} and {{#released}}…{{/released}} are
// kept until and from the first release with Mac and Windows installers. That is decided by
// CHANGELOG.md alone: when its newest version is no longer FROM, the pages change over.
import { cpSync, existsSync, mkdirSync, readFileSync, readdirSync, writeFileSync } from "node:fs";
import { createHash } from "node:crypto";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const root = join(dirname(fileURLToPath(import.meta.url)), "..");
const read = (p) => readFileSync(join(root, p), "utf8").replace(/\r\n/g, "\n");
const arg = (name) => (process.argv.includes(name) ? process.argv[process.argv.indexOf(name) + 1] : undefined);
const fail = (why) => {
  console.error(`site/build.mjs: ${why}`);
  process.exit(1);
};
const must = (value, what) => value || fail(`could not read ${what}; the source changed shape`);

export const REPO = "https://github.com/Axis-Analytica/charted";
export const NOTICE = "charted works with Power BI project files. It is not affiliated with or endorsed by Microsoft. Power BI is a trademark of Microsoft.";

/** The last release without Mac and Windows installers, .pbix files and the rest of
 * CHANGELOG.md's Unreleased list. */
const FROM = "1.7.0";
const version = arg("--as") ?? must(/^## \[(\d+\.\d+\.\d+)\]/m.exec(read("CHANGELOG.md")), "the newest version in CHANGELOG.md")[1];
const released = version !== FROM;

/** When Power BI's answers in conformance/expected.json were recorded. The file carries no
 * date, so it is kept here with the file's fingerprint: record new answers and the build
 * stops until both are updated. */
const RECORDED = { date: "3 November 2026", sha: "60199b7150a01be3" };

// ---------------------------------------------------------------- markdown, a little of it

const esc = (s) => s.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;").replace(/"/g, "&quot;");
/** Where a link in docs/*.md goes on the site: a page here, or the file on GitHub. */
function href(to, from) {
  if (/^https?:/.test(to)) return to;
  if (to.startsWith("#")) return `${REPO}/blob/main/${from}${to}`;
  const [file, hash] = to.split("#");
  const page = { "dax-support.md": "dax.html", "KNOWN-LIMITS.md": "limits.html", "powerbi.md": "compatibility.html" }[file];
  if (page) return page;
  const path = new URL(file, `https://x/${from}`).pathname.slice(1);
  return `${REPO}/blob/main/${path}${hash ? `#${hash}` : ""}`;
}
function inline(md, from) {
  const code = [];
  return esc(md.replace(/`([^`]+)`/g, (_, c) => `\u0000${code.push(c) - 1}\u0000`))
    .replace(/\\([*\\])/g, "\u0001$1")
    .replace(/\[([^\]]+)\]\(([^)]+)\)/g, (_, text, to) => `<a href="${href(to, from)}">${text}</a>`)
    .replace(/\*\*(.+?)\*\*/g, "<strong>$1</strong>")
    .replace(/(?<!\u0001)\*(.+?)(?<!\u0001)\*/g, "<em>$1</em>")
    .replace(/\u0001/g, "")
    .replace(/\u0000(\d+)\u0000/g, (_, i) => `<code>${esc(code[i])}</code>`);
}
/** The rows of the markdown table whose header starts with `first`. */
function mdTable(path, first) {
  const lines = read(path).split("\n");
  const at = lines.findIndex((l) => l.startsWith(`| ${first} |`));
  if (at < 0) fail(`no table headed "${first}" in ${path}`);
  const rows = [];
  for (let i = at + 2; lines[i]?.startsWith("|"); i++) rows.push(lines[i].slice(1, -1).split(/(?<!\\)\|/).map((c) => inline(c.trim(), path)));
  return rows;
}
/** A table that turns into a list of cards on a phone. The roles keep it a table for
 * screen readers when the styles change its display. */
function table(caption, heads, rows, cls = "") {
  const cells = (r) => r.map((c, i) => (i === 0 ? `<th scope="row" role="rowheader">${c}</th>` : `<td role="cell"${c ? ` data-label="${esc(heads[i])}"` : ' class="empty"'}>${c}</td>`)).join("");
  return [
    `<table role="table"${cls ? ` class="${cls}"` : ""}>`,
    `<caption>${caption}</caption>`,
    `<thead role="rowgroup"><tr role="row">${heads.map((h) => `<th scope="col" role="columnheader">${h}</th>`).join("")}</tr></thead>`,
    `<tbody role="rowgroup">`,
    ...rows.map((r) => `<tr role="row">${cells(r)}</tr>`),
    `</tbody></table>`,
  ].join("\n");
}

// ---------------------------------------------------------------- DAX: what is evaluated, what was compared

const support = read("docs/dax-support.md");
const [evaluatedMd, recognisedMd] = support.split(/^## Recognised.*$/m);
const categories = [];
for (const part of evaluatedMd.split(/^### /m).slice(1)) {
  const functions = [...part.matchAll(/^\| `(([A-Z0-9.]+) \(.*?\))` \| (.*) \|$/gm)].map((m) => ({ signature: m[1], name: m[2], about: m[3] }));
  if (functions.length) categories.push({ name: part.slice(0, part.indexOf("\n")).trim(), functions });
}
const functions = categories.flatMap((c) => c.functions);
if (functions.length !== Number(must(/^## Evaluated \((\d+) functions\)/m.exec(support), "the count in docs/dax-support.md")[1])) fail("docs/dax-support.md lists a different number of functions than it says");
const recognised = [...must(recognisedMd, "the recognised functions in docs/dax-support.md").matchAll(/`([A-Z0-9.]+)`/g)].map((m) => m[1]);

const expectedText = read("conformance/expected.json");
const sha = createHash("sha256").update(expectedText).digest("hex").slice(0, 16);
if (sha !== RECORDED.sha) fail(`conformance/expected.json changed. Set RECORDED in this file to the day Power BI's answers were recorded, and sha to ${sha}`);
const expected = JSON.parse(expectedText).results;
const queries = JSON.parse(read("conformance/queries.json")).queries;
const known = JSON.parse(read("conformance/known.json"));
const answered = queries.filter((q) => expected[q.id]?.hash === q.hash);
const waiting = queries.length - answered.length;
const differ = answered.filter((q) => q.id in known).length;

/** The test model's measures, from the Power BI project the queries run against. */
const measures = new Map();
const tables = "conformance/golden/golden.SemanticModel/definition/tables";
for (const f of readdirSync(join(root, tables)).sort())
  for (const m of `${read(`${tables}/${f}`)}\n\n`.matchAll(/\n\tmeasure (?:'((?:[^']|'')+)'|(\S+)) =([\s\S]*?)(?=\n\t\t\w+(?::| =)|\n\n)/g)) measures.set((m[1] ?? m[2]).replace(/''/g, "'"), m[3]);
/** The functions a measure uses, with those of the measures it refers to. */
function uses(name, seen = new Set()) {
  if (seen.has(name)) return new Set();
  seen.add(name);
  const dax = (measures.get(name) ?? fail(`conformance/golden has no measure "${name}"`)).replace(/"(?:[^"]|"")*"/g, '""');
  const out = new Set([...dax.matchAll(/([A-Z][A-Z0-9.]*)\s*\(/g)].map((m) => m[1]));
  for (const m of dax.matchAll(/(?<!['\w\]])\[([^\]]+)\]/g)) if (measures.has(m[1])) for (const f of uses(m[1], seen)) out.add(f);
  return out;
}
const usedIn = (list) => new Set([...new Set(list.map((q) => q.measure))].flatMap((m) => [...uses(m)]));
const compared = usedIn(answered);
const pending = usedIn(queries.filter((q) => !answered.includes(q)));
/** Functions with a use of their own (not just alongside others) in the queries that wait. */
const PARTLY = ["FORMAT", "KEEPFILTERS"].filter((f) => compared.has(f) && pending.has(f));
const status = (f) => (PARTLY.includes(f) ? "Partly" : compared.has(f) ? "Yes" : "Not yet");
const count = (s) => functions.filter((f) => status(f.name) === s).length;
const slug = (s) => s.toLowerCase().replace(/[^a-z0-9]+/g, "-");
const badge = (s) => `<span class="tag ${{ Yes: "yes", Partly: "part", "Not yet": "no" }[s]}">${s}</span>`;

const daxTables = categories
  .map((c) => `<section id="${slug(c.name)}">\n<h3>${c.name} <span class="count">${c.functions.length}</span></h3>\n${table(`${c.name} functions`, ["Function", "What it does", "Compared with Power BI"], c.functions.map((f) => [`<code>${esc(f.signature)}</code>`, esc(f.about), badge(status(f.name))]), "dax quiet-caption")}\n</section>`)
  .join("\n");

// ---------------------------------------------------------------- the agents charted knows

const provider = read("crates/agent/src/provider.rs");
const vendorPages = [...must(/VENDOR_PAGES: \[&str; \d+\] = \[([\s\S]*?)\];/.exec(provider), "VENDOR_PAGES in provider.rs")[1].matchAll(/"([^"]+)"/g)].map((m) => m[1]);
const signIns = [...provider.matchAll(/impl Provider for (\w+) \{([\s\S]*?)\n\}/g)].filter((m) => /Runs::Pane/.test(m[2])).map((m) => ({
  label: must(/fn label[\s\S]*?"([^"]+)"/.exec(m[2]), `${m[1]}'s label`)[1],
  page: vendorPages[Number(must(/VENDOR_PAGES\[(\d)\]/.exec(m[2]), `${m[1]}'s page`)[1])],
  login: [...must(/fn sign_in\b[\s\S]*?\[([^\]]+)\]\.map/.exec(m[2]), `${m[1]}'s sign-in`)[1].matchAll(/"([^"]+)"/g)].map((x) => x[1]).join(" "),
  pane: true,
}));
const terminals = [...provider.matchAll(/TerminalAgent = TerminalAgent \{\s*id: "[^"]+",\s*label: "([^"]+)",\s*install_url: VENDOR_PAGES\[(\d)\],\s*login: &\[([^\]]+)\]/g)].map((m) => ({ label: m[1], page: vendorPages[Number(m[2])], login: [...m[3].matchAll(/"([^"]+)"/g)].map((x) => x[1]).join(" "), pane: false }));
const agents = [...signIns, ...terminals];
if (agents.length !== vendorPages.length) fail(`read ${agents.length} agents from provider.rs, which lists ${vendorPages.length} pages`);

// ---------------------------------------------------------------- the rest

const visuals = JSON.parse(read("crates/agent/src/catalog.json")).visuals.map((v) => v.label);
const limits = must(/<!-- site:limits -->([\s\S]*?)<!-- \/site:limits -->/.exec(read("docs/KNOWN-LIMITS.md")), "the site:limits part of docs/KNOWN-LIMITS.md")[1]
  .trim()
  .split(/^### /m)
  .slice(1)
  .map((part) => {
    const [title, ...body] = part.trim().split("\n");
    const items = body.join("\n").split(/^- /m).slice(1).map((i) => `<li>${inline(i.replace(/\s*\n\s*/g, " ").trim(), "docs/KNOWN-LIMITS.md")}</li>`);
    return `<section>\n<h2 id="${title.toLowerCase().replace(/[^a-z]+/g, "-")}">${esc(title)}</h2>\n<ul>\n${items.join("\n")}\n</ul>\n</section>`;
  })
  .join("\n");
const n = (x) => x.toLocaleString("en-US");

// ---------------------------------------------------------------- pictures

/** The size of a WebP file, so that a page keeps the room for it while it loads. */
function webpSize(path) {
  const b = readFileSync(join(root, path));
  const kind = b.toString("latin1", 12, 16);
  if (kind === "VP8X") return [b.readUIntLE(24, 3) + 1, b.readUIntLE(27, 3) + 1];
  if (kind !== "VP8 ") fail(`${path} is not a lossy WebP`);
  return [b.readUInt16LE(26) & 0x3fff, b.readUInt16LE(28) & 0x3fff];
}
/** {{picture name | alt}}: name-light.webp, name-dark.webp in dark, and on a phone
 * name-small-*.webp when there is one. */
function picture(name, alt) {
  const file = (n) => `img/${n}.webp`;
  const size = (n) => {
    if (!existsSync(join(root, "site/public", file(n)))) fail(`site/public/${file(n)} is missing`);
    return webpSize(`site/public/${file(n)}`);
  };
  const source = (n, media) => {
    const [w, h] = size(n);
    return `<source srcset="${file(n)}" media="${media}" width="${w}" height="${h}">`;
  };
  const dark = "(prefers-color-scheme: dark)", phone = "(max-width: 40rem)";
  const small = existsSync(join(root, "site/public", file(`${name}-small-light`)));
  const sources = [...(small ? [source(`${name}-small-dark`, `${phone} and ${dark}`), source(`${name}-small-light`, phone)] : []), source(`${name}-dark`, dark)];
  const [w, h] = size(`${name}-light`);
  return `<picture>${sources.join("")}<img src="${file(`${name}-light`)}" width="${w}" height="${h}" alt="${esc(alt)}"></picture>`;
}

/** The sample gallery, as the app has it: the titles and questions of samples.ts and the
 * pictures beside it, copied here so that they are never older than the app's. */
const samples = [...read("ui/src/gallery/samples.ts").matchAll(/ id: "([^"]+)",\s*title: msg\("([^"]+)"\),\s*company: "([^"]+)",[^?]*?question: msg\("([^"]+)"\)/g)].map(([, id, title, company, question]) => ({ id, title, company, question }));
if (samples.length !== 5) fail(`read ${samples.length} samples from ui/src/gallery/samples.ts; index.html says five`);
const copies = new Map(samples.flatMap((s) => ["light", "dark"].map((mode) => [`img/gallery-${s.id}-${mode}.webp`, readFileSync(join(root, `ui/src/gallery/pictures/${s.id}-${mode}.webp`))])));
const gallery = `<ul class="samples" tabindex="0" aria-label="The sample reports">\n${samples
  .map((s) => {
    const at = `img/gallery-${s.id}`;
    return `<li><picture><source srcset="${at}-dark.webp" media="(prefers-color-scheme: dark)"><img src="${at}-light.webp" width="640" height="360" loading="lazy" alt="The page of the sample ${esc(s.title)}"></picture><strong>${esc(s.title)}</strong> <span>${esc(s.question)}</span></li>`;
  })
  .join("\n")}\n</ul>`;

// The app's themes, for the row of them on the home page.
const themes = read("ui/src/design/appThemes.ts");
const named = [...themes.matchAll(/\n {4}id: "(\w+)",\n {4}name: "(\w+)"/g)].map(([, id, name]) => ({ id, name }));
const colour = (id, k) => must(new RegExp(`id: "${id}",[\\s\\S]*?\\b${k}: "(#[0-9a-f]{6})"`).exec(themes), `${id}'s ${k}`)[1];
const swatches = named.map(({ id }) => `.themes .t-${id} { background: ${colour(id, "panel")}; color: ${colour(id, "text")}; border-color: ${colour(id, "line")}; } .t-${id}::before { background: ${colour(id, "accent")}; }`).join("\n");
const NUMBER = ["No", "One", "Two", "Three", "Four", "Five", "Six", "Seven", "Eight", "Nine", "Ten"];

const values = {
  repo: REPO,
  gallery,
  themes: `<ul class="themes">${named.map((t) => `<li class="t-${t.id}">${t.name}</li>`).join("")}</ul>`,
  themeCount: NUMBER[named.length] ?? String(named.length),
  version,
  next: released ? "" : '<span class="tag next">Next release</span>',
  agree: n(answered.length - differ),
  asked: n(answered.length),
  differ: n(differ),
  waiting: n(waiting),
  recorded: RECORDED.date,
  functions: n(functions.length),
  functionsCompared: n(count("Yes")),
  functionsPartly: n(count("Partly")),
  functionsPartlyNames: PARTLY.map((f) => `<code>${f}</code>`).join(" and "),
  functionsNot: n(count("Not yet")),
  recognised: recognised.map((f) => `<code>${f}</code>`).join(", "),
  daxIndex: `<ul class="jump">${categories.map((c) => `<li><a href="#${slug(c.name)}">${c.name}</a></li>`).join("")}</ul>`,
  daxTables,
  comes: table("What an import brings into charted", ["Comes across", "Notes"], mdTable("docs/powerbi.md", "Comes across")),
  stays: table("What an import can't bring yet", ["Doesn't come across yet", "What happens"], mdTable("docs/powerbi.md", "Doesn't come across yet")),
  visualCount: String(visuals.length),
  visuals: `<ul class="chips">${visuals.map((v) => `<li>${esc(v)}</li>`).join("")}</ul>`,
  agents: table("The agents charted can start", ["Agent", "Where it runs", "Its own sign-in command", "Its maker's install page"], agents.map((a) => [esc(a.label), a.pane ? "Inside charted, in the Agent pane, with charted's tools" : "In a terminal, with charted's tools added to its own", `<code>${esc(a.login)}</code>`, `<a href="${a.page}">${esc(new URL(a.page).host)}</a>`])),
  limits,
};

// ---------------------------------------------------------------- pages

const NAV = [
  ["install", "Install"],
  ["coming-from-power-bi", "From Power BI"],
  ["compatibility", "What opens"],
  ["dax", "DAX"],
  ["agents", "AI agents"],
  ["limits", "Known limits"],
];
const MARK = `<svg class="mark" viewBox="0 0 24 24" width="24" height="24" aria-hidden="true"><path d="M4 3v17h17" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round" opacity=".55"/><rect x="7" y="13" width="3.2" height="5" rx=".8" opacity=".55"/><rect x="12" y="9" width="3.2" height="9" rx=".8" opacity=".78"/><rect x="17" y="4.5" width="3.2" height="13.5" rx=".8"/></svg>`;

function frame(page, title, description, body) {
  const nav = NAV.map(([id, label]) => `<li><a href="${id}.html"${id === page ? ' aria-current="page"' : ""}>${label}</a></li>`).join("");
  return `<!doctype html>
<!-- Made by site/build.mjs from site/pages/${page}.html. Do not edit. -->
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>${title}</title>
<meta name="description" content="${esc(description)}">
<meta name="color-scheme" content="light dark">
<meta http-equiv="Content-Security-Policy" content="default-src 'none'; style-src 'self'; img-src 'self'; font-src 'self'; base-uri 'none'; form-action 'none'">
<link rel="icon" href="img/mark.svg" type="image/svg+xml">
<link rel="stylesheet" href="style.css">
</head>
<body class="page-${page}">
<a class="skip" href="#main">Skip to the content</a>
<header class="site">
<a class="brand" href="index.html"${page === "index" ? ' aria-current="page"' : ""}>${MARK}charted</a>
<nav aria-label="Pages"><ul>${nav}<li><a href="${REPO}">GitHub</a></li></ul></nav>
</header>
<main id="main">
${body.trim()}
</main>
<footer class="site">
<p class="notice">${NOTICE}</p>
<p>charted is open source, under the <a href="${REPO}/blob/main/LICENSE">Apache License 2.0</a>. This site sets no cookies, runs no scripts and loads nothing from anywhere else.</p>
<ul><li><a href="${REPO}">Source</a></li><li><a href="${REPO}/releases">Releases</a></li><li><a href="${REPO}/blob/main/docs/PRIVACY.md">Privacy</a></li><li><a href="${REPO}/issues/new/choose">Report a problem</a></li></ul>
</footer>
</body>
</html>
`;
}

const out = new Map();
for (const f of readdirSync(join(root, "site/pages")).filter((f) => f.endsWith(".html")).sort()) {
  const src = read(`site/pages/${f}`);
  const [, title, description, body] = must(/^<!--\s*title: (.*)\n\s*description: (.*?)\s*-->\n([\s\S]*)$/.exec(src), `the title and description of site/pages/${f}`);
  const fill = (s) =>
    s
      .replace(/\{\{#(released|unreleased)\}\}([\s\S]*?)\{\{\/\1\}\}\n?/g, (_, when, inner) => ((when === "released") === released ? inner.replace(/^\n/, "") : ""))
      .replace(/\{\{picture ([\w-]+) \| ([^}]+)\}\}/g, (_, name, alt) => picture(name, alt))
      .replace(/ ?\{\{next\}\}/g, (m) => (values.next ? `${m[0] === " " ? " " : ""}${values.next}` : ""))
      .replace(/\{\{(\w+)\}\}/g, (_, k) => values[k] ?? fail(`site/pages/${f} uses {{${k}}}, which build.mjs doesn't make`));
  out.set(f, frame(f.slice(0, -5), title, fill(description), fill(body)));
}

// The app's own colours: Pine in light, Evergreen in dark (ui/src/design/appThemes.ts).
const tokens = (id) => {
  const t = must(new RegExp(`id: "${id}",([\\s\\S]*?)\\n  \\}`).exec(themes), `the ${id} theme`)[1];
  return ["app", "panel", "line", "text", "muted", "accent", "on", "page", "card", "up", "down"].map((k) => `--${k}: ${must(new RegExp(`\\b${k}: "(#[0-9a-f]{6})"`).exec(t), `${id}'s ${k}`)[1]};`).join(" ");
};
out.set("style.css", `/* Made by site/build.mjs from site/style.css and ui/src/design/appThemes.ts. Do not edit. */\n:root { color-scheme: light dark; ${tokens("pine")} }\n@media (prefers-color-scheme: dark) { :root { ${tokens("evergreen")} } }\n${read("site/style.css")}\n/* The themes on the home page. */\n${swatches}\n`);

// The same numbers, written by hand where nothing generates them.
for (const f of ["README.md", "docs/powerbi.md", "docs/demos/launch-video.md"]) {
  const text = read(f).replace(/\s+/g, " ");
  const said = [`${values.agree} of ${values.asked}`, ...(differ ? [] : [`all ${values.asked} test queries`, `all ${values.asked} queries`])];
  if (!said.some((x) => text.includes(x))) fail(`${f} should say ${values.agree} of ${values.asked} (queries that agree with Power BI)`);
  // How many wait for an answer goes stale the same way.
  if (waiting && !new RegExp(`\\b${values.waiting}\\b`).test(text)) fail(`${f} should say that ${values.waiting} queries wait for Power BI's answers`);
  if (f !== "docs/demos/launch-video.md" && !new RegExp(`\\b${values.functions} (DAX )?functions`).test(text)) fail(`${f} should say ${values.functions} functions`);
}

const dest = arg("--out") ?? join(root, "site/public");
if (arg("--as") && !arg("--out")) fail("--as is a preview: give it an --out folder");
if (process.argv.includes("--check")) {
  const stale = [...out].filter(([f, text]) => !existsSync(join(dest, f)) || readFileSync(join(dest, f), "utf8").replace(/\r\n/g, "\n") !== text).map(([f]) => f);
  for (const [f, bytes] of copies) if (!existsSync(join(dest, f)) || !readFileSync(join(dest, f)).equals(bytes)) stale.push(f);
  const extra = readdirSync(dest).filter((f) => /\.(html|css)$/.test(f) && !out.has(f));
  if (stale.length || extra.length) fail(`site/public is out of date (${[...stale, ...extra].join(", ")}): run node site/build.mjs`);
  console.log(`site: ${out.size} files up to date`);
} else {
  mkdirSync(dest, { recursive: true });
  if (arg("--out")) for (const d of ["img", "fonts"]) cpSync(join(root, "site/public", d), join(dest, d), { recursive: true });
  for (const [f, text] of [...out, ...copies]) writeFileSync(join(dest, f), text);
  console.log(`site: ${out.size} files written to ${dest}; ${values.functions} functions, ${count("Yes")} compared, ${count("Partly")} partly, ${count("Not yet")} not; ${values.agree} of ${values.asked} answers agree, ${waiting} wait`);
}
