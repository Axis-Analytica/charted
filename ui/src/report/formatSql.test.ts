import { expect, test } from "vitest";
import { formatSql } from "./formatSql";

test("a line per clause, column and subquery", () => {
  const sql = `WITH a AS (SELECT s."x, y" AS g0, sum(s."Amount") AS v0 FROM "sales" s LEFT JOIN "p" p ON s.k IS NOT DISTINCT FROM p.k WHERE s.q > 1 AND p.c IN ('a, b', 'it''s FROM') GROUP BY 1), b AS (SELECT 1) SELECT * FROM a ORDER BY row_number() OVER (ORDER BY v0), g0 LIMIT 5`;
  expect(formatSql(sql)).toBe(`WITH a AS (
  SELECT s."x, y" AS g0,
    sum(s."Amount") AS v0
  FROM "sales" s
  LEFT JOIN "p" p ON s.k IS NOT DISTINCT FROM p.k
  WHERE s.q > 1
    AND p.c IN ('a, b', 'it''s FROM')
  GROUP BY 1
),
b AS (
  SELECT 1
)
SELECT *
FROM a
ORDER BY row_number() OVER (ORDER BY v0),
  g0
LIMIT 5`);
});

test("only the space between words changes", () => {
  const bare = (s: string) => s.match(/'(?:[^']|'')*'|"(?:[^"]|"")*"|\S/g)!.join("");
  for (const sql of [`select left("a",2), 'x  y' from t -- note\nwhere a=-1`, `SELECT CASE WHEN a>=1 THEN date '2024-01-01' ELSE NULL END::DATE FROM (SELECT * FROM (VALUES (1),(2)) t(a)) q UNION ALL SELECT 1.5e3`]) {
    expect(bare(formatSql(sql))).toBe(bare(sql));
    expect(formatSql(formatSql(sql))).toBe(formatSql(sql));
  }
});
