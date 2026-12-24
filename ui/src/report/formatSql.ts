// Lays out the SQL charted generates so that it can be read: a line per clause, column
// and subquery. Only the space between words changes, never the words, so what is copied
// is the query that runs.

interface Token {
  text: string;
  /** There was space before it. */
  spaced: boolean;
}

const TOKEN = /'(?:[^']|'')*'|"(?:[^"]|"")*"|--[^\n]*|\/\*[\s\S]*?\*\/|[A-Za-z_][\w$]*|\d[\w.]*|::|<=|>=|<>|!=|\|\||\S/g;

function tokens(sql: string): Token[] {
  const out: Token[] = [];
  let end = 0;
  for (const m of sql.matchAll(TOKEN)) {
    out.push({ text: m[0], spaced: m.index > end });
    end = m.index + m[0].length;
  }
  return out;
}

const CLAUSES = new Set(["SELECT", "FROM", "WHERE", "GROUP", "HAVING", "QUALIFY", "WINDOW", "ORDER", "LIMIT", "UNION", "EXCEPT", "INTERSECT"]);
const JOINS = new Set(["LEFT", "RIGHT", "INNER", "FULL", "CROSS", "OUTER", "NATURAL", "SEMI", "ANTI", "ASOF", "POSITIONAL", "JOIN"]);

export function formatSql(sql: string): string {
  const all = tokens(sql);
  const word = (i: number) => all[i]?.text.toUpperCase() ?? "";
  // The brackets open now: a subquery (its indent), or null for any other.
  const open: (number | null)[] = [];
  let indent = 0;
  // Whether each of the queries open is between its WITH and its SELECT, where a comma
  // parts named queries.
  const naming = [false];
  let out = "";
  const line = (by: number) => `\n${"  ".repeat(by)}`;
  all.forEach((tk, i) => {
    const w = word(i);
    // Directly in a query, not inside a function's or an expression's brackets.
    const plain = open.length === 0 || open.at(-1) !== null;
    const before = word(i - 1);
    let gap = tk.spaced ? " " : "";
    if (tk.text === ")") {
      const was = open.pop();
      if (was !== undefined && was !== null) {
        indent = was;
        naming.pop();
        gap = line(indent);
      }
    } else if (i && before === "(" && open.at(-1) !== null && open.length) gap = line(indent);
    else if (i && plain) {
      const join = JOINS.has(w) && !JOINS.has(before) && [0, 1, 2, 3].some((n) => word(i + n) === "JOIN" && [...Array(n).keys()].every((k) => JOINS.has(word(i + k))));
      // "IS NOT DISTINCT FROM" is one comparison.
      if ((CLAUSES.has(w) && !(w === "FROM" && before === "DISTINCT")) || join) gap = line(indent);
      else if (w === "AND" || (before === "," && !naming.at(-1))) gap = line(indent + 1);
      else if (before === ",") gap = line(indent);
    }
    if (before.startsWith("--")) gap = line(indent);
    out += (i ? gap : "") + tk.text;
    if (tk.text === "(") {
      const query = word(i + 1) === "SELECT" || word(i + 1) === "WITH";
      open.push(query ? indent : null);
      if (query) {
        indent += 1;
        naming.push(false);
      }
    }
    if (plain && (w === "WITH" || w === "SELECT")) naming[naming.length - 1] = w === "WITH";
  });
  return out;
}
