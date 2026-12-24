import { beforeEach, expect, test, vi } from "vitest";
import { toast, useToasts } from "./toasts";

const shown = () => useToasts.getState().toasts.map((t) => `${t.kind}: ${t.title}${t.detail ? ` / ${t.detail}` : ""}`);

beforeEach(() => {
  vi.useFakeTimers();
  useToasts.setState({ toasts: [] });
});

test("the same toast again replaces the one showing", () => {
  toast({ kind: "error", title: "charted can't open .pbix files yet", detail: "Save it as a project." });
  const first = useToasts.getState().toasts[0]!.id;
  toast({ kind: "error", title: "charted can't open .pbix files yet", detail: "Save it as a project." });
  expect(shown()).toEqual(["error: charted can't open .pbix files yet / Save it as a project."]);
  // It is a new toast, so the list draws it afresh.
  expect(useToasts.getState().toasts[0]!.id).not.toBe(first);
});

test("toasts that differ in kind, title or detail stack, the repeated one moving to the end", () => {
  toast({ kind: "error", title: "A", detail: "one" });
  toast({ kind: "error", title: "A", detail: "two" });
  toast({ kind: "info", title: "A", detail: "one" });
  toast({ kind: "error", title: "A" });
  expect(shown()).toEqual(["error: A / one", "error: A / two", "info: A / one", "error: A"]);
  toast({ kind: "error", title: "A", detail: "one" });
  expect(shown()).toEqual(["error: A / two", "info: A / one", "error: A", "error: A / one"]);
});

test("a repeated toast that fades is given its full time again", () => {
  toast({ kind: "success", title: "Saved" });
  vi.advanceTimersByTime(3000);
  toast({ kind: "success", title: "Saved" });
  vi.advanceTimersByTime(1000);
  expect(shown()).toEqual(["success: Saved"]);
  vi.advanceTimersByTime(2500);
  expect(shown()).toEqual([]);
});

test("errors stay, and at most four toasts show", () => {
  for (const title of ["1", "2", "3", "4", "5"]) toast({ kind: "error", title });
  vi.advanceTimersByTime(10_000);
  expect(shown()).toEqual(["error: 2", "error: 3", "error: 4", "error: 5"]);
});

test("one that asks to stay stays, and one that can be cancelled is never pushed out", () => {
  const busy = toast({ kind: "info", title: "Exporting", cancel: () => {} });
  toast({ kind: "success", title: "Exported", stay: true });
  for (const title of ["1", "2", "3", "4", "5"]) toast({ kind: "error", title });
  toast({ kind: "info", title: "Exporting", cancel: () => {} });
  vi.advanceTimersByTime(10_000);
  expect(shown().filter((s) => s === "info: Exporting")).toHaveLength(2);
  useToasts.getState().dismiss(busy);
  expect(shown().filter((s) => s === "info: Exporting")).toHaveLength(1);
});
