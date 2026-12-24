import { expect, it } from "vitest";
import type { ExportNote } from "../bridge/generated/ExportNote";
import { groupNotes } from "./exportNotes";

const note = (page: string | null, what: string): ExportNote => ({ level: "different", page, visual: null, what, names: [], happens: "", advice: "" });

it("lists an export's notes by page, those of the whole report first", () => {
  const groups = groupNotes([note("One", "a"), note("One", "b"), note("Two", "c"), note(null, "d")]);
  expect(groups.map((g) => [g.page, g.notes.map((n) => n.what)])).toEqual([
    [null, ["d"]],
    ["One", ["a", "b"]],
    ["Two", ["c"]],
  ]);
  expect(groupNotes([])).toEqual([]);
});
