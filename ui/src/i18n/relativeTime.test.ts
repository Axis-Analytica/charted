import { afterEach, expect, test } from "vitest";
import { relativeTime, textLanguage, useLanguage } from "./index";

const set = (code: string, locale: string) => useLanguage.setState({ code, locale });
const NOW = 1_800_000_000;
const ago = (seconds: number) => relativeTime(NOW - seconds, NOW);

afterEach(() => set("en", "en-US"));

test("times are worded in English by default", () => {
  set("en", "en-US");
  expect(ago(30)).toBe("30 seconds ago");
  expect(ago(4 * 60)).toBe("4 minutes ago");
  expect(ago(3 * 3600)).toBe("3 hours ago");
  expect(ago(86400)).toBe("yesterday");
  expect(ago(5 * 86400)).toBe("5 days ago");
});

test("they follow the app's language, not the region numbers are written for", () => {
  // Arabic chosen for the app on a computer whose region is Australia: the words are
  // Arabic (they used to stay English, drawn right to left as "minutes ago 4").
  set("ar", "en-AU");
  expect(ago(4 * 60)).toBe(new Intl.RelativeTimeFormat("ar-u-nu-latn", { numeric: "auto" }).format(-4, "minute"));
  expect(ago(4 * 60)).not.toMatch(/minutes|ago/);
  expect(ago(4 * 60)).toContain("4");
  // Danish words on an American region, and the other way round.
  set("da", "en-US");
  expect(ago(4 * 60)).toBe("for 4 minutter siden");
  set("en", "da-DK");
  expect(ago(4 * 60)).toBe("4 minutes ago");
});

test("a language charted has no words for reads in English, like the rest of the app", () => {
  set("fr", "fr-FR");
  expect(textLanguage()).toBe("en");
  expect(ago(4 * 60)).toBe("4 minutes ago");
  // A regional variant uses its base language's catalog.
  set("da-DK", "da-DK");
  expect(textLanguage()).toBe("da-DK");
  expect(ago(4 * 60)).toBe("for 4 minutter siden");
});
