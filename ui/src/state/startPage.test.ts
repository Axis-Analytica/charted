import { describe, expect, it } from "vitest";
import { startPage } from "./startPage";

describe("the page a report opens on", () => {
  it("is the first unless the address or the environment names another", () => {
    expect(startPage("", undefined)).toBe(0);
    expect(startPage("?page=2", undefined)).toBe(1);
    expect(startPage("", "2")).toBe(1);
    // The address wins; anything that isn't a page number is the first page.
    expect(startPage("?page=3", "2")).toBe(2);
    for (const bad of ["?page=0", "?page=-1", "?page=x", "?page=1.5"]) expect(startPage(bad, undefined)).toBe(0);
  });
});
