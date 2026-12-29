import { afterEach, describe, expect, it, vi } from "vitest";
import type { AppState } from "../bridge/generated/AppState";
import type { Query } from "../bridge/generated/Query";
import { isDirty, useQueryDraft } from "./state";

vi.stubGlobal("location", { search: "", protocol: "http:", host: "", hash: "" });
const { useApp } = await import("../state/app");
const { followProject } = await import("./follow");

const query = (id: string) => ({ id, name: id, table: id, source: { kind: "reference", query: "x" }, steps: [] }) as unknown as Query;
const open = (path: string | null, ...queries: Query[]) => useApp.setState({ state: { project: path && { path, queries: queries.map((definition) => ({ definition })) } } as unknown as AppState });
const draft = () => useQueryDraft.getState();

describe("the query editor's draft", () => {
  let off = () => {};
  afterEach(() => off());

  it("stays with its project, and never reaches another", () => {
    off = followProject();
    open("/a", query("a"));
    draft().change("New source", [query("a"), query("secret")]);
    // The same project's state arrives all the time: the draft stays.
    open("/a", query("a"));
    expect(draft().queries.map((q) => q.id)).toEqual(["a", "secret"]);
    open("/b", query("b"));
    expect(draft().queries.map((q) => q.id)).toEqual(["b"]);
    expect(draft().past).toEqual([]);
    expect(isDirty(draft().base, draft().queries)).toBe(false);
  });

  it("doesn't pass between two projects that both start empty", () => {
    off = followProject();
    open("/a");
    draft().change("New source", [query("a")]);
    open(null);
    open("/b");
    expect(draft().queries).toEqual([]);
  });
});
