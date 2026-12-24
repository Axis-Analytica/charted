import { expect, it } from "vitest";
import type { ExportNote } from "../bridge/generated/ExportNote";
import { groupNotes } from "./exportNotes";

const note = (page: string | null, what: string, title?: string, names: string[] = []): ExportNote => ({ level: "different", page, visual: title ? { id: title, label: "Card", title } : null, what, names, happens: "", advice: "" });

it("lists an export's notes by page, those of the whole report first", () => {
  const groups = groupNotes([note("One", "a", "x", ["f"]), note("One", "b", "x"), note("One", "a", "y", ["f", "g"]), note("Two", "a", "z"), note(null, "d")]);
  expect(groups.map((g) => [g.page, g.lines.map((n) => [n.what, n.visuals.map((v) => v.title), n.names])])).toEqual([
    [null, [["d", [], []]]],
    [
      "One",
      [
        ["a", ["x", "y"], ["f", "g"]],
        ["b", ["x"], []],
      ],
    ],
    ["Two", [["a", ["z"], []]]],
  ]);
  expect(groupNotes([])).toEqual([]);
});
