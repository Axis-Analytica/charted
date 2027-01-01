import { beforeEach, describe, expect, it, vi } from "vitest";
import type { AppState } from "../bridge/generated/AppState";
import type { Query } from "../bridge/generated/Query";
import type { Request } from "../bridge/generated/Request";

vi.stubGlobal("location", { search: "", protocol: "http:", host: "", hash: "" });

/** What reached the shell and the core, in order. */
const log: string[] = [];
const query = (id: string) => ({ id, name: id, table: id, source: { kind: "reference", query: "x" }, steps: [] }) as unknown as Query;
let revision = 0;
const state = (path: string | null, dirty: boolean, ...queries: Query[]) => ({ revision: ++revision, project: path && { path, name: "P", dirty, queries: queries.map((definition) => ({ definition })) } }) as unknown as AppState;
let core: AppState;
let refuse: string | null = null;
vi.mock("../bridge", async () => ({
  ...(await vi.importActual<object>("../bridge/transport")),
  transport: {
    async rpc(r: Request) {
      if (r.type !== "state") log.push(r.type);
      if (r.type === refuse) throw { code: "invalid", message: "no" };
      if (r.type === "applyQueries") core = state("/a", true, ...r.queries);
      if (r.type === "save") core = state("/a", false, ...core.project!.queries.map((q) => q.definition));
      if (r.type === "closeProject" || r.type === "discardAndClose") core = state(null, false);
      return core;
    },
    async unapplied(on: boolean) {
      log.push(`unapplied ${on}`);
    },
    async quit() {
      log.push("quit");
    },
    async quitQuestion(heard: boolean) {
      log.push(heard ? "heard" : "kept");
    },
  },
}));

const { useApp } = await import("../state/app");
const { useQueryDraft, isDirty } = await import("../query/state");
const { followProject } = await import("../query/follow");
const { answer, answerUnapplied, beforeSwitch, beforeUpdate, cancelLeave, closeProject, closeRequested, followDraft, quit, replaceProject, useLeave } = await import("./leave");

const question = () => useLeave.getState().asking?.question ?? null;
const hasDraft = () => isDirty(useQueryDraft.getState().base, useQueryDraft.getState().queries);
const still = () => new Promise((r) => setTimeout(r, 5));
followProject();
followDraft();

describe("leaving with changes in Transform data that weren't applied", () => {
  beforeEach(async () => {
    refuse = null;
    useLeave.setState({ asking: null });
    core = state(null, false);
    useApp.setState({ state: core });
    core = state("/a", false, query("a"));
    useApp.setState({ state: core });
    useQueryDraft.getState().change("New source", [query("a"), query("b")]);
    await still();
    log.length = 0;
  });

  it("tells the shell as they come and go", async () => {
    useQueryDraft.getState().undo();
    useQueryDraft.getState().redo();
    await still();
    expect(log.at(-1)).toBe("unapplied true");
    useQueryDraft.getState().undo();
    await still();
    expect(log.at(-1)).toBe("unapplied false");
  });

  it("asks when the shell stopped the window from closing, and quits without them only then", async () => {
    await closeRequested();
    expect(question()).toBe("apply");
    expect(log).toEqual(["heard"]);
    await answerUnapplied(false);
    // The shell hears that they may go before it is asked to quit: else it would ask again.
    expect(log).toEqual(["heard", "unapplied false", "quit"]);
    expect(question()).toBeNull();
  });

  it("cancelled, nothing is lost and the shell goes on asking", async () => {
    quit();
    cancelLeave();
    await still();
    expect(log).toEqual(["kept"]);
    expect(hasDraft()).toBe(true);
  });

  it("applies them and saves, without a second question", async () => {
    quit();
    await answerUnapplied(true);
    expect(question()).toBeNull();
    expect(hasDraft()).toBe(false);
    expect(log.filter((l) => !l.startsWith("unapplied"))).toEqual(["applyQueries", "save", "quit"]);
    expect(log.at(-2)).toBe("unapplied false");
  });

  it("applied but not saved, it stays and asks about saving", async () => {
    refuse = "save";
    quit();
    await answerUnapplied(true);
    expect(question()).toBe("save");
    expect(useLeave.getState().applying).toBe(false);
    expect(hasDraft()).toBe(false);
    expect(log).not.toContain("quit");
    refuse = null;
    await answer("save");
    expect(log.at(-1)).toBe("quit");
  });

  it("closes the project once they are applied and saved", async () => {
    closeProject();
    await answerUnapplied(true);
    expect(log.filter((l) => !l.startsWith("unapplied"))).toEqual(["applyQueries", "save", "closeProject"]);
  });

  it("stays when they can't be applied", async () => {
    refuse = "applyQueries";
    closeProject();
    await answerUnapplied(true);
    expect(question()).toBe("apply");
    expect(useLeave.getState().applying).toBe(false);
    expect(hasDraft()).toBe(true);
    expect(log).toEqual(["applyQueries"]);
  });

  it("left behind, they are still there when the question about saving is cancelled", async () => {
    core = state("/a", true, query("a"));
    useApp.setState({ state: core });
    quit();
    await answerUnapplied(false);
    expect(question()).toBe("save");
    cancelLeave();
    expect(hasDraft()).toBe(true);
    // The next time it is asked anew.
    quit();
    expect(question()).toBe("apply");
  });

  it("backing out of choosing the next project keeps them; opening it, also the same, does not", async () => {
    beforeSwitch(() => {});
    await answerUnapplied(false);
    expect(hasDraft()).toBe(true);
    beforeSwitch(() => replaceProject({ type: "openProject", path: "/a" }));
    expect(question()).toBe("apply");
    await answerUnapplied(false);
    expect(hasDraft()).toBe(false);
  });

  it("an update that fails leaves them guarded, and one refused doesn't ask about them twice", async () => {
    const answers = [false, true];
    const install = vi.fn(async () => {
      log.push("install");
      return answers.shift()!;
    });
    beforeUpdate(install);
    await answerUnapplied(false);
    await still();
    expect(question()).toBeNull();
    expect(log).toEqual(["unapplied false", "install", "unapplied false", "install", "unapplied true"]);
    expect(hasDraft()).toBe(true);
  });
});
