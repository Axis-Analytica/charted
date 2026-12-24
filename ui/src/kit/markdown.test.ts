import { describe, expect, it } from "vitest";
import { createElement } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import { Markdown, parseBlocks, parseInline } from "./Markdown";

describe("markdown", () => {
  it("reads emphasis, nested and escaped", () => {
    expect(parseInline("a **bold *and italic*** b")).toEqual([
      { kind: "text", text: "a " },
      { kind: "bold", children: [{ kind: "text", text: "bold " }, { kind: "italic", children: [{ kind: "text", text: "and italic" }] }] },
      { kind: "text", text: " b" },
    ]);
    expect(parseInline("\\*not\\* ~~gone~~ `x*y`")).toEqual([
      { kind: "text", text: "*not* " },
      { kind: "strike", children: [{ kind: "text", text: "gone" }] },
      { kind: "text", text: " " },
      { kind: "code", text: "x*y" },
    ]);
  });
  it("leaves unclosed markers, spaced stars and snake_case alone", () => {
    expect(parseInline("2 * 3 and **open")).toEqual([{ kind: "text", text: "2 * 3 and **open" }]);
    expect(parseInline("total_sales_ytd")).toEqual([{ kind: "text", text: "total_sales_ytd" }]);
  });
  it("reads links", () => {
    expect(parseInline("see [the docs](https://x.org/a)")).toEqual([
      { kind: "text", text: "see " },
      { kind: "link", url: "https://x.org/a", children: [{ kind: "text", text: "the docs" }] },
    ]);
  });
  it("reads text with a color, size and font of its own", () => {
    expect(parseInline('Spend [**by \\[area\\]**]{color=#808080 size=16 font="Segoe UI"} now')).toEqual([
      { kind: "text", text: "Spend " },
      { kind: "styled", color: "#808080", size: 16, font: "Segoe UI", children: [{ kind: "bold", children: [{ kind: "text", text: "by [area]" }] }] },
      { kind: "text", text: " now" },
    ]);
    expect(parseInline("[[notes](https://x.org)]{size=20}")).toEqual([
      { kind: "styled", size: 20, children: [{ kind: "link", url: "https://x.org", children: [{ kind: "text", text: "notes" }] }] },
    ]);
  });
  it("takes nothing else in braces for a look", () => {
    for (const s of ["[a]{color=red}", "[a]{color=#12345}", "[a]{size=big}", "[a]{size=0}", "[a]{style=x}", "[a]{color=#123456;background=red}", "[a] {size=9}", "[a]{}", "{size=9}", "[a]{color=#123456 }"]) expect(parseInline(s)).toEqual([{ kind: "text", text: s }]);
  });
  it("draws the look, relative to the text around it, and only where text can have one", () => {
    const html = (size?: number) => renderToStaticMarkup(createElement(Markdown, { text: "# [Big]{size=70}\na [b [c]{size=10}]{color=#ff0000 size=40}", size }));
    expect(html(20)).toContain('<h1><span class="md-styled" style="font-size:2em">Big</span></h1>');
    expect(html(20)).toContain('<span class="md-styled" style="color:#ff0000;font-size:2em">b <span class="md-styled" style="font-size:0.25em">c</span></span>');
    expect(html()).not.toContain("style=");
  });
  it("isn't slowed or broken by brackets without end", () => {
    const start = Date.now();
    parseInline("[".repeat(3_000) + "x" + "]{size=9}".repeat(3_000));
    expect(Date.now() - start).toBeLessThan(2_000);
  });
  it("shows a line far longer than any text as it is, at once", () => {
    const start = Date.now();
    for (const s of ["[".repeat(200_000), "*a ".repeat(70_000)]) expect(parseInline(s)).toEqual([{ kind: "text", text: s }]);
    expect(Date.now() - start).toBeLessThan(2_000);
  });
  it("reads headings, lists and paragraphs with line breaks", () => {
    const b = parseBlocks("# Sales\nline one\nline two\n\n- a\n- **b**\n1. one");
    expect(b.map((x) => x.kind)).toEqual(["heading", "paragraph", "list", "list"]);
    expect(b[1]).toMatchObject({ kind: "paragraph", lines: [[{ text: "line one" }], [{ text: "line two" }]] });
    expect(b[2]).toMatchObject({ kind: "list", ordered: false });
    expect(b[3]).toMatchObject({ kind: "list", ordered: true, items: [[{ text: "one" }]] });
  });
});
