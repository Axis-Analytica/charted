// Writes the shapes the map visual draws (ui/src/report/maps/*.json) from Natural Earth's
// public-domain files (https://www.naturalearthdata.com/about/terms-of-use/):
//
//   node tools/map-shapes.mjs <folder with the GeoJSON files>
//
// The files, from https://github.com/nvkelso/natural-earth-vector/tree/master/geojson:
// ne_50m_admin_0_countries.geojson and ne_50m_admin_1_states_provinces.geojson. The app
// ships the shapes and fetches nothing. Natural Earth draws who controls a place; here a
// place goes with the country whose ISO 3166 code it has, so Crimea is drawn with Ukraine,
// Somaliland with Somalia and Northern Cyprus with Cyprus.
//
// places.json has the names of each area's places, which is all that matching needs, and
// every other file the shapes of one area: { c: code, g: polygons }; a polygon is a list of rings; a ring is
// whole numbers, x and y in hundredths of a degree, each the step from the one before.
import { mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { fileURLToPath } from "node:url";

const from = process.argv[2];
if (!from) throw new Error("usage: node tools/map-shapes.mjs <folder>");
const out = fileURLToPath(new URL("../ui/src/report/maps/", import.meta.url));
mkdirSync(out, { recursive: true });
const read = (name) => JSON.parse(readFileSync(join(from, `${name}.geojson`), "utf8")).features;

/** Countries whose states are in the file, by code. */
const STATES = ["US", "AU", "BR", "CA", "CN", "ID", "IN", "RU", "ZA"];

/** What a place is called first, where Natural Earth's English name is another place's. */
const FIRST = { "US-DC": "District of Columbia", "RU-ALT": "Altai Krai", "RU-MOS": "Moscow Oblast", "BR-DF": "Federal District" };

function ring(points, scale, east) {
  const at = points.map(([x, y]) => [Math.round((east && x < 0 ? x + 360 : x) * scale) * (100 / scale), Math.round(y * scale) * (100 / scale)]);
  // Neighbours share their border's points, so what goes is the same on both sides:
  // repeats, and points on a straight line between their neighbours.
  const kept = at.filter((p, i) => i === 0 || p[0] !== at[i - 1][0] || p[1] !== at[i - 1][1]);
  const turns = kept.filter((p, i) => {
    const [a, b] = [kept[i - 1], kept[i + 1]];
    return !a || !b || (p[0] - a[0]) * (b[1] - p[1]) !== (p[1] - a[1]) * (b[0] - p[0]);
  });
  if (turns.length < 4) return null;
  let [px, py] = [0, 0];
  return turns.flatMap(([x, y]) => {
    const step = [Math.round(x - px), Math.round(y - py)];
    [px, py] = [x, y];
    return step;
  });
}

function polygons(geometry, scale, east) {
  const all = geometry.type === "Polygon" ? [geometry.coordinates] : geometry.coordinates;
  const drawn = all.map((p) => p.map((r) => ring(r, scale, east)).filter(Boolean)).filter((p) => p.length);
  // A place too small for these steps (Monaco, Vatican City) is kept in finer ones.
  return drawn.length || scale >= 100 ? drawn : polygons(geometry, 100, east);
}

const names = (...list) => [...new Set(list.flatMap((n) => (n ? String(n).split("|") : [])).map((n) => n.trim()).filter((n) => n && n !== "-99"))];

/** How the map compares names (`plain` in ui/src/report/maps/places.ts does the same). */
const plain = (s) => s.normalize("NFD").replace(/\p{M}/gu, "").toLowerCase().replace(/&/g, " and ").replace(/[^\p{L}\p{N}]+/gu, " ").trim();

const places = {};

function write(name, shapes) {
  shapes.sort((a, b) => (a.c < b.c ? -1 : 1));
  const codes = new Map();
  for (const s of shapes) {
    if (codes.has(s.c)) throw new Error(`${name}: two shapes have the code ${s.c}`);
    codes.set(s.c, s);
  }
  // A name two places share finds neither, unless it is the first name of just one.
  const owners = new Map();
  for (const s of shapes) for (const n of new Set(s.n.map(plain))) owners.set(n, [...(owners.get(n) ?? []), s]);
  for (const [n, all] of owners) {
    if (all.length < 2) continue;
    const first = all.filter((s) => plain(s.n[0]) === n);
    if (first.length > 1) throw new Error(`${name}: ${first.map((s) => s.c).join(" and ")} are both called ${n}`);
    for (const s of all) if (s !== first[0]) s.n = s.n.filter((x) => plain(x) !== n);
    console.log(`  ${name}: "${n}" is shared by ${all.map((s) => s.c).join(", ")}; kept for ${first[0]?.c ?? "none"}`);
  }
  const bare = shapes.filter((s) => !s.g.length).map((s) => s.n[0]);
  if (bare.length) throw new Error(`${name}: nothing to draw for ${bare.join(", ")}`);
  places[name] = Object.fromEntries(shapes.map((s) => [s.c, s.n]));
  const text = `[\n${shapes.map(({ c, g }) => JSON.stringify({ c, g })).join(",\n")}\n]\n`;
  writeFileSync(join(out, `${name}.json`), text);
  console.log(name, shapes.length, `${Math.round(text.length / 1024)} KB`);
}

const countries = read("ne_50m_admin_0_countries");
const country = (code) => countries.find((f) => f.properties.ADM0_A3 === code);
const parts = (f) => (f.geometry.type === "Polygon" ? [f.geometry.coordinates] : f.geometry.coordinates);
function give(to, more) {
  const all = [...parts(to), ...more];
  to.geometry = { type: "MultiPolygon", coordinates: all };
}
const within = ([x, y], r) => r.reduce((is, [a, b], i) => {
  const [c, d] = r[(i + 1) % r.length];
  return b > y !== d > y && x < ((c - a) * (y - b)) / (d - b) + a ? !is : is;
}, false);
{
  // Crimea is a polygon of its own in Russia's shape.
  const [russia, crimea] = [country("RUS"), parts(country("RUS")).filter((p) => within([34.3, 45.2], p[0]))];
  if (crimea.length !== 1 || within([37.6, 55.7], crimea[0][0])) throw new Error("Crimea is no longer a polygon of its own");
  russia.geometry = { type: "MultiPolygon", coordinates: parts(russia).filter((p) => p !== crimea[0]) };
  give(country("UKR"), crimea);
  give(country("SOM"), parts(country("SOL")));
  give(country("CYP"), parts(country("CYN")));
}
const seen = new Set();
write(
  "world",
  countries
    .filter((f) => !["ATA", "SOL", "CYN"].includes(f.properties.ADM0_A3))
    // A country comes before the territories that carry its code.
    .sort((a, b) => Number(a.properties.TYPE === "Dependency") - Number(b.properties.TYPE === "Dependency"))
    .map(({ properties: p, geometry }) => {
      const iso = p.ISO_A2_EH;
      const code = iso !== "-99" && !seen.has(iso) ? iso : p.ADM0_A3;
      seen.add(code);
      return { c: code, n: names(p.NAME_EN, p.NAME, p.NAME_LONG, p.ADMIN, p.FORMAL_EN, p.NAME_AR, code === iso ? p.ISO_A3_EH : ""), g: polygons(geometry, 20, false) };
    }),
);
const states = read("ne_50m_admin_1_states_provinces");
for (const country of STATES) {
  const own = states.filter((f) => f.properties.iso_a2 === country && f.properties.iso_3166_2.startsWith(`${country}-`));
  // Russia goes on past 180 degrees: it is drawn in one piece.
  write(
    country,
    own.map(({ properties: p, geometry }) => {
      const code = p.iso_3166_2.replace(/~$/, "");
      // The short name people write is ISO's own: NSW, not Natural Earth's NS.
      return { c: code, n: names(FIRST[code], p.name_en, p.name, p.name_alt, p.woe_name, code.replace(/^..-/, "")), g: polygons(geometry, 50, country === "RU") };
    }),
  );
}
const lines = Object.entries(places).map(([area, all]) => `${JSON.stringify(area)}:{\n${Object.entries(all).map(([c, n]) => `${JSON.stringify(c)}:${JSON.stringify(n)}`).join(",\n")}\n}`);
writeFileSync(join(out, "places.json"), `{${lines.join(",\n")}}\n`);
