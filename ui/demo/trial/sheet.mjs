// A trial's pages under each other with a caption each, wide enough to read on a phone:
//   node demo/trial/sheet.mjs <captions.json> <out.png>      (from ui/)
// The captions file is { "title": …, "pages": [{ "file": …, "caption": …, "note": … }] }.
import { readFileSync } from "node:fs";
import { chromium } from "@playwright/test";

const [from, to] = process.argv.slice(2);
const { title, pages } = JSON.parse(readFileSync(from, "utf8"));
const esc = (s) => s.replace(/[&<>]/g, (c) => `&#${c.charCodeAt(0)};`);
const img = (f) => `data:image/png;base64,${readFileSync(f).toString("base64")}`;
const browser = await chromium.launch({ executablePath: process.env.CHROMIUM_PATH || undefined });
const page = await browser.newPage({ viewport: { width: 720, height: 1000 }, deviceScaleFactor: 2 });
await page.setContent(`<style>body{margin:0;padding:24px;background:#fff;font:20px/1.4 system-ui;color:#1b1b1b}h1{font-size:32px;margin:0 0 20px}figure{margin:0 0 36px}figcaption{margin-bottom:10px}b{font-size:24px}span{display:block;color:#555}img{width:100%;border:1px solid #d5d5d5;border-radius:6px;display:block}</style><h1>${esc(title)}</h1>${pages.map((p) => `<figure><figcaption><b>${esc(p.caption)}</b><span>${esc(p.note)}</span></figcaption><img src="${img(p.file)}"></figure>`).join("")}`);
await page.waitForTimeout(500);
await page.screenshot({ path: to, fullPage: true });
await browser.close();
