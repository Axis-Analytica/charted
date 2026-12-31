// The search of the visual gallery: by name first, and then by what a visual is good for
// ("over time", "ranking"), so that Enter still adds the one whose name was typed.
import { GOOD_FOR } from "./goodFor";
import { VISUAL_KEYWORDS, type VisualDef, VISUALS } from "./registry";

/** The visuals that match, best first. `t`: the interface's language, searched as well as
 * English for the names. */
export function findVisuals(search: string, t: (text: string) => string): VisualDef[] {
  const q = search.trim().toLowerCase();
  if (!q) return VISUALS;
  const named = VISUALS.filter((d) => [t(d.label), d.label, d.type, ...(VISUAL_KEYWORDS[d.type] ?? [])].some((w) => w.toLowerCase().includes(q)));
  // From the start of a word: "able" is not what a table's note is about. One letter says nothing.
  const noted = (d: VisualDef) => q.length > 1 && ` ${t(GOOD_FOR[d.type] ?? "").toLowerCase()}`.includes(` ${q}`);
  return [...named, ...VISUALS.filter((d) => !named.includes(d) && noted(d))];
}
