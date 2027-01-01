import { afterEach, describe, expect, it, vi } from "vitest";
vi.mock("../report/PrintLayout", () => ({ usePrint: () => false }));
vi.mock("../bridge", () => ({ transport: {} }));
let view = "report";
vi.mock("./layout", () => ({ activeView: () => view }));
import { useApp } from "../state/app";
import { nextSize, SIZES, zoomTarget } from "./interfaceSize";

/** An element inside elements of these classes (or roles). */
const inside = (...around: string[]) => ({ closest: (q: string) => (q.split(", ").some((s) => around.includes(s)) ? {} : null) }) as unknown as Element;
const project = (open: boolean) => useApp.setState({ state: { project: open ? {} : null } as never });

describe("what the zoom keys are for", () => {
  afterEach(() => {
    view = "report";
    project(false);
  });
  it("is the page or the diagram while the keyboard is on it, else the interface", () => {
    project(true);
    vi.stubGlobal("document", { body: {}, documentElement: {} });
    expect(zoomTarget(inside(".report-center"))).toBe("page");
    expect(zoomTarget(inside(".model-canvas"))).toBe("model");
    expect(zoomTarget(inside("section.pane"))).toBe("interface");
    // A dialog over the page is no part of it.
    expect(zoomTarget(inside(".report-center", '[role="dialog"]'))).toBe("interface");
    for (const [v, target] of [["report", "page"], ["model", "model"], ["data", "interface"], ["query", "interface"]] as const) {
      view = v;
      expect(zoomTarget(null)).toBe(target);
      expect(zoomTarget(inside(".toolbar"))).toBe(target);
    }
    vi.unstubAllGlobals();
  });
  it("is the interface while no project is open", () => {
    vi.stubGlobal("document", { body: {}, documentElement: {} });
    project(false);
    expect(zoomTarget(null)).toBe("interface");
    vi.unstubAllGlobals();
  });
});

describe("the sizes", () => {
  it("go a step at a time and stop at the ends", () => {
    expect(SIZES.map((s) => nextSize(s, 1))).toEqual([...SIZES.slice(1), 200]);
    expect(SIZES.map((s) => nextSize(s, -1))).toEqual([80, ...SIZES.slice(0, -1)]);
  });
});
