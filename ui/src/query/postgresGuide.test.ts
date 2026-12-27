import { describe, expect, it } from "vitest";
import type { PostgresTrouble } from "../bridge/generated/PostgresTrouble";
import { needsPassword, postgresGuide, sourceMessage } from "./postgresGuide";

const TROUBLES: Record<PostgresTrouble, string> = {
  password: "ann",
  host: "db.example",
  refused: "5433",
  timeout: "db.example",
  database: "shop",
  notAllowed: "it said no",
  encryption: "it said no",
  busy: "it said no",
  lost: "db.example",
  table: "public.orders",
  permission: "public.orders",
  other: "it said no",
};

const error = (trouble: string) => ({
  code: "postgres",
  message: "in English",
  detail: JSON.stringify({ trouble, host: "db.example", port: 5433, database: "shop", user: "ann", table: "public.orders", said: "it said no" }),
});

describe("a PostgreSQL error", () => {
  it("names what it is about, for every trouble", () => {
    for (const [trouble, names] of Object.entries(TROUBLES)) {
      const text = sourceMessage(error(trouble));
      expect(text, trouble).toContain(names);
      expect(text, trouble).not.toContain("in English");
      expect(text, trouble).not.toMatch(/%\d/);
    }
  });

  it("asks for a password when there is none, or it was refused", () => {
    for (const code of ["password", "passwordRefused"]) {
      expect(needsPassword({ code, detail: "ann@db:5432/shop" })).toBe("ann@db:5432/shop");
      expect(sourceMessage({ code, message: "", detail: "ann@db:5432/shop" })).toContain("ann@db:5432/shop");
    }
    expect(needsPassword({ code: "consent", detail: "postgres" })).toBeNull();
  });

  it("leaves other errors as they are", () => {
    expect(postgresGuide({ code: "invalid", message: "no" })).toBeNull();
    expect(sourceMessage(new Error("no"))).toBe("no");
  });
});
