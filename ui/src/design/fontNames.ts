// Report font names: the bundled fonts (fonts.ts loads them), Power BI's usual names with
// a bundled stand-in, and the CSS font list for a name. No imports, so tests and the
// theme code can use it without the app.
/** The bundled fonts, by the name reports use, with the name each is loaded under. */
export const BUNDLED: Record<string, string> = {
  Inter: "Inter Variable",
  Roboto: "Roboto Variable",
  "Open Sans": "Open Sans Variable",
  Lato: "Lato",
  Montserrat: "Montserrat Variable",
  Poppins: "Poppins",
  "Source Sans 3": "Source Sans 3 Variable",
  "Noto Sans": "Noto Sans Variable",
  Nunito: "Nunito Variable",
  "IBM Plex Sans": "IBM Plex Sans Variable",
  Oswald: "Oswald Variable",
  Merriweather: "Merriweather Variable",
  Lora: "Lora Variable",
  "Playfair Display": "Playfair Display Variable",
  "Roboto Mono": "Roboto Mono Variable",
};

/** Power BI's common fonts and what stands in when one isn't installed: fonts a system may
 * have with the same letter widths, then a bundled one. Names starting with "charted" are
 * faces in standins.css: a bundled font drawn at the size that gives its letters the
 * missing font's width (and, for Semibold and Light, its weight), so that text takes the
 * room it was laid out for. */
export const POWER_BI: Record<string, string[]> = {
  "Segoe UI": ["Selawik", "charted Segoe UI", "Open Sans"],
  "Segoe UI Semibold": ["Selawik Semibold", "charted Segoe UI Semibold", "Open Sans"],
  "Segoe UI Light": ["Selawik Light", "charted Segoe UI Light", "Open Sans"],
  DIN: ["Bahnschrift", "Roboto"],
  Arial: ["Liberation Sans", "Arimo", "Helvetica", "Roboto"],
  Helvetica: ["Arial", "Liberation Sans", "Arimo", "Roboto"],
  Calibri: ["Carlito", "Source Sans 3"],
  Candara: ["Nunito"],
  Corbel: ["Source Sans 3"],
  Verdana: ["DejaVu Sans", "Noto Sans"],
  Tahoma: ["charted Tahoma", "Noto Sans"],
  "Trebuchet MS": ["Source Sans 3"],
  Georgia: ["Gelasio", "charted Georgia", "Merriweather"],
  Cambria: ["Caladea", "Lora"],
  "Times New Roman": ["Liberation Serif", "Tinos", "Times", "charted Times New Roman", "Lora"],
  "Courier New": ["Liberation Mono", "Cousine", "Roboto Mono"],
  Consolas: ["Roboto Mono"],
};

/** Other names report files use for those fonts. */
const ALIASES: Record<string, string> = {
  "segoe ui bold": "charted Segoe UI Bold",
  "segoe (bold)": "charted Segoe UI Bold",
  "wf_segoe-ui_bold": "charted Segoe UI Bold",
  "wf_segoe-ui_semibold": "Segoe UI Semibold",
  "wf_segoe-ui_normal": "Segoe UI",
  "wf_segoe-ui_light": "Segoe UI Light",
  "wf_standard-font": "DIN",
  "wf_standard-font_light": "DIN",
};
const BY_NAME: Record<string, string[]> = Object.fromEntries(Object.entries(POWER_BI).map(([k, v]) => [k.toLowerCase(), v]));

export const quote = (f: string) => (/^[\w-]+$/.test(f) && !/^\d/.test(f) ? f : `"${f.replace(/["\\]/g, "")}"`);

/** A CSS font-family list for a report's font name (which may itself be a list, as in
 * Power BI themes): each name, the font it's loaded under, its stand-in, then the UI's
 * font. Undefined for no name, so the inherited font applies. */
export function fontStack(name: unknown): string | undefined {
  if (typeof name !== "string" || !name.trim()) return undefined;
  const out: string[] = [];
  const add = (f: string | undefined) => f && !out.includes(f) && out.push(f);
  for (const raw of name.replace(/[;{}]/g, "").split(",")) {
    const f = raw.trim().replace(/^['"]|['"]$/g, "");
    if (!f || /^(sans-serif|serif|monospace|system-ui)$/i.test(f)) continue;
    add(f);
    if (Object.hasOwn(BUNDLED, f)) add(BUNDLED[f]);
    const alias = Object.hasOwn(ALIASES, f.toLowerCase()) ? ALIASES[f.toLowerCase()]! : undefined;
    if (alias === "charted Segoe UI Bold") {
      add(alias);
      add(BUNDLED["Open Sans"]);
      continue;
    }
    if (alias) add(alias);
    const key = (alias ?? f).toLowerCase();
    for (const standIn of Object.hasOwn(BY_NAME, key) ? BY_NAME[key]! : []) add(BUNDLED[standIn] ?? standIn);
  }
  return out.length ? `${out.map(quote).join(", ")}, var(--font-ui, sans-serif)` : undefined;
}

/** The font list of a text box, which may name the theme's own fonts: "Heading" is its
 * title font and "Body" its label font (Power BI's defaults where the theme names none). */
export function textFont(name: unknown): string | undefined {
  if (name === "Heading") return `var(--report-title-font, ${fontStack("DIN")})`;
  if (name === "Body") return `var(--report-font, ${fontStack("Segoe UI")})`;
  return fontStack(name);
}
