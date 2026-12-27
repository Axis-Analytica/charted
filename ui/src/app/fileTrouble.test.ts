import { expect, it } from "vitest";
import { cantWrite, fileTrouble } from "./fileTrouble";

const error = (code: string) => ({ code, message: "in English", detail: "/work/P/page.json" });

it("says the same trouble in the same words for a save, an export and a template", () => {
  for (const [code, words] of [
    ["DiskFull", "The disk is full"],
    ["FileInUse", "Another program has the file open"],
    ["NotAllowed", "charted may not write there"],
  ] as const) {
    const save = fileTrouble(error(`save${code}`))!;
    const other = error(code.charAt(0).toLowerCase() + code.slice(1));
    for (const said of [save.detail, fileTrouble(other)!.detail, cantWrite(other, "/work/P/page.json")!]) {
      expect(said).toContain(words);
      expect(said).toContain("/work/P/page.json");
    }
    expect(save.title).toBe("The project wasn't saved");
    expect(save.detail).toContain("your changes are still here");
  }
});

it("leaves other errors alone", () => {
  expect(fileTrouble(error("project"))).toBeNull();
  expect(fileTrouble(new Error("x"))).toBeNull();
});
