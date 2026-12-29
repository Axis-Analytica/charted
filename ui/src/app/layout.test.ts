import { describe, expect, it } from "vitest";
import type { Workspace } from "../bridge/generated/Workspace";
import { activeLayout, columnAt, frontOf, paneOf, spotsAt, withHidden, withoutPanes, withPanes } from "./layoutModel";

const ws: Workspace = {
  active: "b",
  version: 3,
  profiles: [
    { id: "a", name: "A", layout: { panes: {}, hidden: [] } },
    { id: "b", name: "B", layout: { panes: { agent: { place: "float" } }, hidden: ["x"] } },
  ],
};

describe("layouts", () => {
  it("read the active profile, with default places", () => {
    const l = activeLayout(ws);
    expect(paneOf(l, "agent").place).toBe("float");
    expect(paneOf(l, "fields").place).toBe("right");
    expect(paneOf(l, "bookmarks").place).toBe("hidden");
    expect(activeLayout(null).hidden).toEqual([]);
  });
  it("start with Visualizations on the left, Fields on the right and the agent below", () => {
    const l = activeLayout(null);
    expect(spotsAt(l, "left")).toEqual([["filters", "visualizations"]]);
    expect(spotsAt(l, "right")).toEqual([["fields"]]);
    expect(spotsAt(l, "bottom")).toEqual([["agent"]]);
    expect(frontOf(l, ["filters", "visualizations"])).toBe("visualizations");
    expect(paneOf(l, "bookmarks").home).toBe("right");
  });
  it("change size together, hide commands and go back to the start", () => {
    let l = withPanes(activeLayout(ws), ["filters", "visualizations"], { width: 300 });
    expect(paneOf(l, "filters")).toEqual({ place: "left", slot: 0, width: 300 });
    expect(paneOf(l, "visualizations").width).toBe(300);
    l = withHidden(l, ["y", "x"], true);
    expect(l.hidden).toEqual(["x", "y"]);
    expect(withHidden(l, ["x"], false).hidden).toEqual(["y"]);
    expect(withoutPanes({ ...l, bottomHeight: 300 })).toEqual({ panes: {}, hidden: ["x", "y"] });
  });
  it("give way to one column when the page would be small", () => {
    const l = activeLayout(null);
    // 264 and 248 of panes, 520 of page.
    expect(columnAt(l, 1032)).toBeNull();
    expect(columnAt(l, 1031)).toEqual(["filters", "visualizations", "fields"]);
    // The agent stays beside the column while there is room for both.
    const agent = withPanes(l, ["agent"], { place: "left" });
    expect(columnAt(agent, 1000)).not.toContain("agent");
    expect(columnAt(agent, 900)).toContain("agent");
    // Wide enough, they stand where they were put, however many there are.
    expect(columnAt(agent, 1240)).toBeNull();
    // Along the bottom it takes no width.
    expect(columnAt(withPanes(l, ["agent"], { place: "bottom" }), 1032)).toBeNull();
    expect(columnAt({ ...l, panes: Object.fromEntries(["filters", "visualizations", "fields"].map((p) => [p, { place: "hidden" as const }])) }, 300)).toBeNull();
  });
});
