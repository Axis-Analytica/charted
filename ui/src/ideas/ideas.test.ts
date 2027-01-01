import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";
import { IDEAS, matches } from "./ideas";

const catalog = (lang: string) => JSON.parse(readFileSync(new URL(`../../../i18n/${lang}.json`, import.meta.url), "utf8")) as Record<string, string>;
const english = (s: string) => s;
const first = (text: string, t = english) => matches(text, t)[0]?.id;

describe("the ready-made model for an idea", () => {
  it("is found from a plain description", () => {
    for (const [text, id] of [
      ["I want to open a small café with two shops and see what sells", "cafe"],
      ["I'd like to see what sells in my shop, a bakery", "cafe"],
      ["We sell candles online", "retail-sales"],
      ["A plumber with many clients and projects", "trades"],
      ["A barber with three chairs", "salon"],
      ["my dad is a plumber and has no idea which jobs make money", "trades"],
      ["Yoga studio, members pay monthly", "gym"],
      ["Three holiday cabins by a lake", "stays"],
      ["An app people subscribe to", "subscriptions"],
      ["Are our donations going up?", "charity"],
      ["the dentist's appointments", "clinic"],
      ["Parcels that come too late", "deliveries"],
      ["How is the sales team doing against quota", "sales-target"],
      ["SUPPORT TICKETS!!", "support-desk"],
    ] as const)
      expect(first(text), text).toBe(id);
  });

  it("doesn't take a short word for the start of another", () => {
    expect(matches("Apples and pears", english)).toEqual([]);
    expect(first("a barber")).toBe("salon");
    expect(matches("", english)).toEqual([]);
    expect(matches("?!", english)).toEqual([]);
  });

  it("is found in the other languages too, and from English words there", () => {
    const da = catalog("da");
    const ar = catalog("ar");
    const say = (c: Record<string, string>) => (s: string) => c[s] ?? s;
    expect(first("Jeg vil åbne en frisørsalon", say(da))).toBe("salon");
    expect(first("Vi udlejer sommerhuse", say(da))).toBe("stays");
    expect(first("أريد فتح المقهى", say(ar))).toBe("cafe");
    expect(first("عيادة أسنان", say(ar))).toBe("clinic");
    expect(first("a gym", say(ar))).toBe("gym");
  });

  it("has every model once", () => {
    expect(new Set(IDEAS.map((i) => i.id)).size).toBe(IDEAS.length);
  });
});
