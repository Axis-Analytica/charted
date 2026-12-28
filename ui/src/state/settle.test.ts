import { describe, expect, it } from "vitest";
import { decides, settle, settled, track } from "./settle";

const later = () => {
  let done!: () => void;
  let fail!: (e: unknown) => void;
  const work = new Promise<void>((ok, no) => ((done = ok), (fail = no)));
  return { work, done, fail };
};

describe("waiting for what is under way", () => {
  it("counts saves and edits, not a refresh", () => {
    expect(decides({ type: "save" })).toBe(true);
    expect(decides({ type: "saveBundle" })).toBe(true);
    expect(decides({ type: "commit" })).toBe(true);
    expect(decides({ type: "refresh" } as never)).toBe(false);
    expect(decides({ type: "state" })).toBe(false);
  });

  it("waits for all of it, for what is started meanwhile, and past a failure", async () => {
    expect(settled()).toBe(true);
    const [save, edit] = [later(), later()];
    track(save.work).catch(() => {});
    let over = false;
    const wait = settle().then(() => (over = true));
    track(edit.work);
    save.fail(new Error("the disk is full"));
    await new Promise((r) => setTimeout(r));
    expect(over).toBe(false);
    expect(settled()).toBe(false);
    edit.done();
    await wait;
    expect(settled()).toBe(true);
  });
});
