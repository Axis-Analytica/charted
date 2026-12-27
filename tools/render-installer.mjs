// Draws the pictures of the Windows setup programs from the icon, as the 24-bit BMP files
// NSIS and WiX take (bin/icons runs it):
//   node tools/render-installer.mjs pkgbuild/charted.svg src-tauri/windows [folder for PNGs]
// The sizes are theirs. The backgrounds that the pages' own black text lies on, or that
// meet a page's own white, are plain white.
import { mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { createRequire } from "node:module";
import { join } from "node:path";

const { chromium } = createRequire(new URL("../ui/package.json", import.meta.url))("@playwright/test");
const [svg, out, previews] = process.argv.slice(2);
const icon = `data:image/svg+xml;base64,${readFileSync(svg).toString("base64")}`;
const font = readFileSync(new URL("../site/public/fonts/inter.woff2", import.meta.url)).toString("base64");

const GREEN = "#24764a";
const DARK = "#154a2d";
const PAPER = "#fbfbf4";
const ORANGE = "#f7a04f";

/** The panel at the side: the mark, and a chart that rises to its orange point. */
const panel = (w, h) => {
  const bars = [0.2, 0.31, 0.27, 0.43, 0.52];
  const step = (w - 36) / bars.length;
  const top = bars.map((b) => h - b * h * 0.62);
  const x = (i) => 18 + i * step;
  const last = bars.length - 1;
  return `<svg width="${w}" height="${h}" viewBox="0 0 ${w} ${h}" style="position:absolute;left:0;top:0">
    <defs><linearGradient id="g" x1=".2" y1="0" x2=".8" y2="1"><stop stop-color="${GREEN}"/><stop offset="1" stop-color="${DARK}"/></linearGradient></defs>
    <rect width="${w}" height="${h}" fill="url(#g)"/>
    ${bars.map((_, i) => `<rect x="${x(i)}" y="${top[i]}" width="${step - 6}" height="${h - top[i]}" rx="3" fill="${PAPER}" opacity="${0.1 + i * 0.035}"/>`).join("")}
    <circle cx="${x(last) + (step - 6) / 2}" cy="${top[last] - 13}" r="6" fill="${ORANGE}"/>
    <g transform="translate(18 24) scale(2.1)">
      <path d="M7.6 5.70V20.6M3.40 16.4H18.30" fill="none" stroke="${PAPER}" stroke-width="2.8" stroke-linecap="round"/>
      <path d="M7.6 1.85L10.90 6.0H4.30ZM22.15 16.4L18.00 19.70V13.10Z" fill="${PAPER}" stroke="${PAPER}" stroke-width="0.9" stroke-linejoin="round"/>
      <circle cx="15.6" cy="8.5" r="3.2" fill="${ORANGE}"/>
    </g>
    <text x="21" y="104" font-size="25" font-weight="650" letter-spacing="-.5" fill="${PAPER}">charted</text>
  </svg>`;
};
/** The icon at `left`, and the name. */
const row = (left, h, size, text) => `<img src="${icon}" width="${size}" height="${size}" style="position:absolute;left:${left}px;top:${(h - size) / 2}px">
  <span style="position:absolute;left:${left + size + 9}px;top:0;line-height:${h - 2}px;font-size:${text}px;font-weight:650;letter-spacing:-.4px;color:${DARK}">charted</span>`;

const PICTURES = [
  // NSIS: the welcome and finish pages' side, and the top of the pages between.
  { name: "sidebar", w: 164, h: 314, html: panel(164, 314) },
  { name: "header", w: 150, h: 57, html: row(12, 57, 36, 21) },
  // The .msi: the first and last page's whole background, and the top of the others.
  { name: "msi-dialog", w: 493, h: 312, html: panel(164, 312) },
  { name: "msi-banner", w: 493, h: 58, html: `<img src="${icon}" width="38" height="38" style="position:absolute;right:14px;top:10px">` },
];

/** 24-bit, uncompressed, rows from the bottom up and filled to four bytes. */
function bmp(w, h, rgba) {
  const stride = Math.ceil((w * 3) / 4) * 4;
  const b = Buffer.alloc(54 + stride * h);
  b.write("BM");
  b.writeUInt32LE(b.length, 2);
  b.writeUInt32LE(54, 10);
  b.writeUInt32LE(40, 14);
  b.writeInt32LE(w, 18);
  b.writeInt32LE(h, 22);
  b.writeUInt16LE(1, 26);
  b.writeUInt16LE(24, 28);
  b.writeUInt32LE(stride * h, 34);
  // 96 dots to the inch.
  b.writeInt32LE(3780, 38);
  b.writeInt32LE(3780, 42);
  for (let y = 0; y < h; y++)
    for (let x = 0; x < w; x++) {
      const from = (y * w + x) * 4;
      const to = 54 + (h - 1 - y) * stride + x * 3;
      b[to] = rgba[from + 2];
      b[to + 1] = rgba[from + 1];
      b[to + 2] = rgba[from];
    }
  return b;
}

const browser = await chromium.launch({ executablePath: process.env.CHROMIUM_PATH || undefined });
const page = await browser.newPage();
for (const { name, w, h, html } of PICTURES) {
  await page.setViewportSize({ width: w, height: h });
  await page.setContent(`<style>@font-face{font-family:Inter;font-weight:100 900;src:url(data:font/woff2;base64,${font})}body{margin:0;background:#fff;font-family:Inter;-webkit-font-smoothing:antialiased}</style>${html}`);
  await page.evaluate(async () => {
    await document.fonts.load("650 20px Inter");
    await Promise.all([...document.images].map((i) => i.decode()));
  });
  const png = await page.screenshot();
  const rgba = await page.evaluate(async (data) => {
    const img = new Image();
    img.src = data;
    await img.decode();
    const c = new OffscreenCanvas(img.width, img.height).getContext("2d");
    c.drawImage(img, 0, 0);
    return [...c.getImageData(0, 0, img.width, img.height).data];
  }, `data:image/png;base64,${png.toString("base64")}`);
  if (rgba.length !== w * h * 4) throw new Error(`${name} came out in another size`);
  writeFileSync(join(out, `${name}.bmp`), bmp(w, h, rgba));
  if (previews) {
    mkdirSync(previews, { recursive: true });
    writeFileSync(join(previews, `setup-${name}.png`), png);
  }
}
await browser.close();
