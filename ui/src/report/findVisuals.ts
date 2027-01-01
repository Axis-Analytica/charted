// The search of the visual gallery: the visual with that very name, then names that start
// with it, names with a word that does, any other part of a name, another word for it, and
// what it is good for ("over time", "ranking"). Enter adds the first, so it has to be the
// one whose name was typed, or begun.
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
    if (local.startsWith(q) || english.startsWith(q)) return 2;
    if (` ${local}`.includes(` ${q}`) || ` ${english}`.includes(` ${q}`)) return 3;
    if (local.includes(q) || english.includes(q)) return 4;
    if (other(d).includes(q)) return 5;
    if (other(d).some((w) => w.includes(q))) return 6;
    return noted(d) ? 7 : 8;
  };
  return VISUALS.map((d) => ({ d, rank: rank(d) }))
    .filter((x) => x.rank < 8)
    .sort((a, b) => a.rank - b.rank)
    .map((x) => x.d);
}
