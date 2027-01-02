// Which place a value names: a country by its name or ISO code, or a state of one of the
// countries whose states the map has. Names only, so it needs none of the shapes.
import places from "./places.json";

export type Area = keyof typeof places;
export const AREAS = Object.keys(places) as Area[];
export const isArea = (v: unknown): v is Area => AREAS.includes(v as Area);

/** What people write that Natural Earth doesn't have. */
const ALSO: Partial<Record<Area, Record<string, string[]>>> = {
  world: {
    BN: ["Brunei Darussalam"],
    BO: ["Bolivia, Plurinational State of"],
    CD: ["DR Congo", "DRC", "Congo, Democratic Republic of the", "Democratic Republic of Congo", "Congo-Kinshasa"],
    CG: ["Congo", "Congo-Brazzaville"],
    CI: ["Cote d'Ivoire", "Ivory Coast"],
    CV: ["Cape Verde", "Cabo Verde"],
    CZ: ["Czech Republic", "Czechia"],
    FM: ["Micronesia"],
    GB: ["UK", "U.K.", "Great Britain", "Britain"],
    IR: ["Iran"],
    KP: ["North Korea", "Korea, Democratic People's Republic of"],
    KR: ["South Korea", "Korea, Republic of"],
    LA: ["Laos", "Lao PDR"],
    MD: ["Moldova"],
    MK: ["Macedonia", "North Macedonia"],
    MM: ["Burma", "Myanmar"],
    NL: ["Holland", "The Netherlands"],
    PS: ["Palestine", "State of Palestine"],
    RU: ["Russia", "Russian Federation"],
    SY: ["Syria"],
    SZ: ["Swaziland", "Eswatini"],
    TL: ["East Timor", "Timor-Leste"],
    TR: ["Turkey", "Türkiye"],
    TW: ["Taiwan", "Taiwan, Province of China"],
    TZ: ["Tanzania"],
    US: ["USA", "U.S.", "U.S.A.", "United States", "America"],
    VA: ["Vatican", "Holy See"],
    VE: ["Venezuela"],
    VN: ["Vietnam", "Viet Nam"],
  },
  AU: { "AU-ACT": ["A.C.T."] },
  US: { "US-DC": ["Washington DC", "Washington D.C."] },
};

/** How names are compared: no accents, capitals or punctuation (tools/map-shapes.mjs does
 * the same when it looks for names two places share). */
export const plain = (s: string) =>
  s
    .normalize("NFD")
    .replace(/\p{M}/gu, "")
    .toLowerCase()
    .replace(/&/g, " and ")
    .replace(/[^\p{L}\p{N}]+/gu, " ")
    .trim();

/** The kind of place, which one list writes and the next leaves out: Omsk, Omsk Oblast. */
const KIND = /^(?:state|province|republic|region) of (?:the )?| (?:autonomous okrug|okrug|oblast|krai|kray|republic|province|state|region)$/;

const KIND_OF = "~";
const tables = new Map<string, Map<string, string>>();

/** An area's places by every name they go by, with the countries' names in `locale`. */
function namesOf(area: Area, locale: string): Map<string, string> {
  const id = `${area}|${locale}`;
  const have = tables.get(id);
  if (have) return have;
  const out = new Map<string, string>();
  const add = (name: string | undefined, code: string) => {
    const n = name && plain(name);
    if (n && !out.has(n)) out.set(n, code);
  };
  const all = Object.entries(places[area] as Record<string, string[]>);
  // A code is its own place's, whatever else is called so.
  for (const [code] of all) add(code, code);
  for (const [code, names] of all) for (const n of names) add(n, code);
  for (const [code, names] of Object.entries(ALSO[area] ?? {})) for (const n of names) add(n, code);
  if (area === "world") {
    const local = new Intl.DisplayNames([locale], { type: "region", fallback: "none" });
    for (const [code] of all) if (code.length === 2) add(local.of(code), code);
  }
  // States go by their names without the kind too, unless that is two places: Moscow is a
  // city and an oblast, so "Moscow Region" is neither.
  if (area !== "world") {
    const short = new Map<string, string | null>();
    for (const [name, code] of out) {
      const s = name.replace(KIND, "");
      short.set(s, (short.get(s) ?? code) === code && short.get(s) !== null ? code : null);
    }
    for (const [s, code] of short) if (code) out.set(KIND_OF + s, code);
  }
  tables.set(id, out);
  return out;
}

/** The code of the place `value` names in `area`, or null. */
export function placeOf(value: unknown, area: Area, locale: string): string | null {
  if (value === null || value === undefined) return null;
  const names = namesOf(area, locale);
  const text = String(value);
  const n = plain(text);
  return names.get(n) ?? names.get(n.replace(/^the /, "")) ?? names.get(plain(text.replace(/\s*[([].*$/, ""))) ?? names.get(KIND_OF + n.replace(KIND, "")) ?? null;
}

/** The area most of these values name places in. CA, IN and GA are states and countries
 * both: then the field's own name decides, and after it, short codes are states. */
export function areaOf(values: readonly unknown[], field: string, locale: string): Area {
  const distinct = [...new Set(values.filter((v) => v !== null && v !== undefined).map(String))].slice(0, 500);
  const found = new Map(AREAS.map((a) => [a, distinct.filter((v) => placeOf(v, a, locale)).length]));
  const states = AREAS.filter((a) => a !== "world").sort((a, b) => found.get(b)! - found.get(a)!)[0]!;
  const [world, state] = [found.get("world")!, found.get(states)!];
  if (world !== state) return world > state ? "world" : states;
  if (!state) return "world";
  if (/countr|nation|land$/i.test(field)) return "world";
  if (/state|province|region|territor/i.test(field)) return states;
  return distinct.every((v) => /^[A-Z]{2,3}$/.test(v)) ? states : "world";
}
