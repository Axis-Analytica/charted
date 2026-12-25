// Draws an SVG as square PNGs, in the browser Playwright uses for the tests:
//   node tools/render-icons.mjs in.svg 32:a.png 64:b.png …
import { readFileSync } from "node:fs";
import { createRequire } from "node:module";

const { chromium } = createRequire(new URL("../ui/package.json", import.meta.url))("@playwright/test");
const [svg, ...outs] = process.argv.slice(2);
const source = `data:image/svg+xml;base64,${readFileSync(svg).toString("base64")}`;
const browser = await chromium.launch({ executablePath: process.env.CHROMIUM_PATH || undefined });
const page = await browser.newPage();
for (const out of outs) {
  const [, size, path] = /^(\d+):(.+)$/.exec(out);
  await page.setViewportSize({ width: Number(size), height: Number(size) });
  await page.setContent(`<style>body{margin:0}img{display:block}</style><img src="${source}" width="${size}" height="${size}">`);
  await page.locator("img").evaluate((img) => img.decode());
  await page.screenshot({ path, omitBackground: true });
}
await browser.close();
