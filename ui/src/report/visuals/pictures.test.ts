import { createElement } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it } from "vitest";
import type { Model } from "../../bridge/generated/Model";
import type { Projection } from "../../bridge/generated/Projection";
import { CellPicture, isPicture, pictureSource } from "./pictures";

const svg = (body: string) => decodeURIComponent(pictureSource(`data:image/svg+xml;utf8,${body}`)!.slice("data:image/svg+xml,".length));

describe("pictures in cells", () => {
  it("draws the picture a value holds, whatever its colors are written with", () => {
    expect(pictureSource("data:image/png;base64,iVBO\nRw==")).toBe("data:image/png;base64,iVBORw==");
    expect(svg("<svg fill='#ff0000' width='100%'/>")).toBe("<svg fill='#ff0000' width='100%'/>");
    expect(svg("%3Csvg fill='%23ff0000'/%3E")).toBe("<svg fill='#ff0000'/>");
    // What is written can't end the address or the attribute it is put in.
    expect(pictureSource("data:image/svg+xml,<svg a=\"#\"/>")).toBe("data:image/svg+xml,%3Csvg%20a%3D%22%23%22%2F%3E");
  });
  it("fetches nothing and draws nothing else", () => {
    for (const v of ["https://x.org/a.png", "//x.org/a.png", "file:///etc/passwd", "javascript:alert(1)", "data:text/html,<script>1</script>", "data:image/png,plain", "data:image/svg+xmlx,<svg/>", "", null, undefined, 5, "data:image/svg+xml,\ud800", `data:image/png;base64,${"A".repeat(8_000_000)}`]) expect(pictureSource(v)).toBeNull();
  });
  it("puts a picture that means harm in an image's source, never in the page", () => {
    const src = pictureSource("data:image/svg+xml,\"><script>alert(1)</script><svg onload='alert(1)'/>")!;
    const html = renderToStaticMarkup(createElement(CellPicture, { src, alt: "x", height: 40 }));
    expect(html).toMatch(/^<img [^<>]*\/>$/);
    expect(html).not.toMatch(/script>|onload=/);
  });
  it("goes by the data category", () => {
    const m = { tables: [{ id: "t", columns: [{ id: "c", dataCategory: "ImageUrl" }, { id: "d", dataCategory: "City" }], measures: [{ id: "m", extras: { powerbi: { dataCategory: "ImageUrl" } } }, { id: "n" }] }] } as unknown as Model;
    const col = (column: string, aggregation: Projection["aggregation"] = null) => ({ field: { kind: "column", table: "t", column }, aggregation, displayName: null }) as Projection;
    const measure = (id: string) => ({ field: { kind: "measure", table: "t", measure: id }, aggregation: null, displayName: null }) as Projection;
    expect([col("c"), col("c", "min"), col("c", "count"), col("d"), measure("m"), measure("n")].map((p) => isPicture(m, p))).toEqual([true, true, false, false, true, false]);
  });
});
