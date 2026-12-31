// The search of the visual gallery: the visual with that very name, then by part of a name,
// by another word for it, and by what it is good for ("over time", "ranking"). Enter adds
// the first, so it has to be the one whose name was typed.
import { GOOD_FOR } from "./goodFor";
import { VISUAL_KEYWORDS, type VisualDef, VISUALS } from "./registry";

/** The visuals that match, best first. `t`: the interface's language, searched as well as
 * English for the names. */
export function findVisuals(search: string, t: (text: string) => string): VisualDef[] {
  const q = search.trim().toLowerCase();
  if (!q) return VISUALS;
  const other = (d: VisualDef) => [d.type, ...(VISUAL_KEYWORDS[d.type] ?? [])].map((w) => w.toLowerCase());
  // From the start of a word: "able" is not what a table's note is about. One letter says nothing.
  const noted = (d: VisualDef) => q.length > 1 && ` ${t(GOOD_FOR[d.type] ?? "").toLowerCase()}`.includes(` ${q}`);
  const rank = (d: VisualDef) => {
    const [local, english] = [t(d.label).toLowerCase(), d.label.toLowerCase()];
    if (local === q) return 0;
    if (english === q) return 1;
    if (local.includes(q) || english.includes(q)) return 2;
    if (other(d).includes(q)) return 3;
    if (other(d).some((w) => w.includes(q))) return 4;
    return noted(d) ? 5 : 6;
  };
  return VISUALS.map((d) => ({ d, rank: rank(d) }))
    .filter((x) => x.rank < 6)
    .sort((a, b) => a.rank - b.rank)
    .map((x) => x.d);
}
