import { describe, expect, it } from "vitest";
import { tidyMenu } from "./ContextMenu";

describe("a context menu", () => {
  it("has no separators that are doubled or at an end", () => {
    const a = { id: "a", label: "", run: () => {} };
    const b = { id: "b", label: "", run: () => {} };
    expect(tidyMenu([null, a, null, null, b, null])).toEqual([a, null, b]);
    expect(tidyMenu([null, null])).toEqual([]);
  });
});
