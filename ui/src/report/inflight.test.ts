import { describe, expect, it } from "vitest";
import { createInflight } from "./inflight";

/** An inflight tracker whose deferred work runs when `turn()` is called. */
function setup() {
  const cancelled: string[][] = [];
  const abandoned: string[] = [];
  let later: (() => void)[] = [];
  const inflight = createInflight((tags) => cancelled.push(tags), (key) => abandoned.push(key), (fn) => later.push(fn));
  const turn = () => {
    while (later.length) {
      const run = later;
      later = [];
      for (const fn of run) fn();
    }
  };
  return { inflight, cancelled, abandoned, turn };
}

describe("visual queries nobody waits for", () => {
  it("are cancelled together when the page is left before they answer", () => {
    const { inflight, cancelled, abandoned, turn } = setup();
    inflight.start("card", ["v1"]);
    inflight.start("table", ["v2", "v2:totals"]);
    const leave = [inflight.wait("card"), inflight.wait("table")];
    for (const release of leave) release();
    expect(cancelled).toEqual([]);
    turn();
    // One request to the core for the whole page.
    expect(cancelled).toEqual([["v1", "v2", "v2:totals"]]);
    expect(abandoned).toEqual(["card", "table"]);
  });

  it("are left alone once they have answered, or while another view still waits", () => {
    const { inflight, cancelled, abandoned, turn } = setup();
    inflight.start("done", ["v1"]);
    const a = inflight.wait("done");
    inflight.finish("done");
    a();
    inflight.start("shared", ["v2"]);
    const first = inflight.wait("shared");
    const second = inflight.wait("shared");
    first();
    turn();
    expect(cancelled).toEqual([]);
    expect(abandoned).toEqual([]);
    second();
    // Releasing twice counts once.
    second();
    turn();
    expect(cancelled).toEqual([["v2"]]);
  });

  it("survive a view that goes away and comes straight back (StrictMode's double effect)", () => {
    const { inflight, cancelled, abandoned, turn } = setup();
    inflight.start("card", ["v1"]);
    const first = inflight.wait("card");
    first();
    const again = inflight.wait("card");
    turn();
    expect(cancelled).toEqual([]);
    expect(abandoned).toEqual([]);
    again();
    turn();
    expect(cancelled).toEqual([["v1"]]);
  });

  it("never cancel the newer query of the same visual", () => {
    const { inflight, cancelled, abandoned, turn } = setup();
    // A slicer changes: the visual's key changes, its tag doesn't. The core replaces the
    // old query itself; cancelling the tag would stop the new one.
    inflight.start("before", ["v1"]);
    const old = inflight.wait("before");
    old();
    inflight.start("after", ["v1"]);
    const next = inflight.wait("after");
    turn();
    expect(cancelled).toEqual([]);
    expect(abandoned).toEqual(["before"]);
    // Leaving the page, then coming back within the same turn: the tag is in use again.
    next();
    inflight.start("back", ["v1"]);
    inflight.wait("back");
    turn();
    expect(cancelled).toEqual([]);
  });
});
