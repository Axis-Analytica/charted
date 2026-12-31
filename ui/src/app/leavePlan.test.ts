import { describe, expect, it } from "vitest";
import { leavePlan, nextQuestion } from "./leavePlan";
import { detectChrome } from "./platform";

describe("leaving a project with unsaved changes", () => {
  it("saves, then closes or carries on", () => {
    expect(leavePlan("close", "save")).toEqual({ requests: ["save", "closeProject"], discardLater: false });
    // Quitting and replacing the project keep it open until the shell quits or the
    // next project takes its place.
    expect(leavePlan("quit", "save")).toEqual({ requests: ["save"], discardLater: false });
    expect(leavePlan("switch", "save")).toEqual({ requests: ["save"], discardLater: false });
    expect(leavePlan("update", "save")).toEqual({ requests: ["save"], discardLater: false });
  });
  it("discards at once when closing, quitting or updating", () => {
    expect(leavePlan("close", "discard")).toEqual({ requests: ["discardAndClose"], discardLater: false });
    expect(leavePlan("quit", "discard")).toEqual({ requests: ["discardAndClose"], discardLater: false });
    expect(leavePlan("update", "discard")).toEqual({ requests: ["discardAndClose"], discardLater: false });
  });
  it("discards only when the next project really opens", () => {
    // Backing out of the file dialog or the New project dialog must lose nothing.
    expect(leavePlan("switch", "discard")).toEqual({ requests: [], discardLater: true });
  });
});

describe("what is asked before leaving", () => {
  it("is about Transform data first, then about saving", () => {
    expect(nextQuestion({ unapplied: true, behind: false, dirty: true })).toBe("apply");
    expect(nextQuestion({ unapplied: true, behind: false, dirty: false })).toBe("apply");
    expect(nextQuestion({ unapplied: true, behind: true, dirty: true })).toBe("save");
    expect(nextQuestion({ unapplied: true, behind: true, dirty: false })).toBeNull();
    expect(nextQuestion({ unapplied: false, behind: false, dirty: true })).toBe("save");
    expect(nextQuestion({ unapplied: false, behind: false, dirty: false })).toBeNull();
  });
});

describe("what frames the window", () => {
  const MAC = "MacIntel";
  const WINDOWS = "Win32";
  const LINUX = "Linux x86_64";
  it("is native only in the desktop app, on macOS and Windows", () => {
    expect(detectChrome(true, MAC, null)).toBe("mac");
    expect(detectChrome(true, WINDOWS, null)).toBe("windows");
    expect(detectChrome(true, LINUX, null)).toBe("plain");
    // A browser has no native menu bar, on a Mac either: the menus stay in the window.
    expect(detectChrome(false, MAC, null)).toBe("plain");
    expect(detectChrome(false, WINDOWS, null)).toBe("plain");
  });
  it("can be set in the address, for the tests", () => {
    expect(detectChrome(false, LINUX, "mac")).toBe("mac");
    expect(detectChrome(true, MAC, "plain")).toBe("plain");
    expect(detectChrome(true, MAC, "other")).toBe("mac");
  });
});
