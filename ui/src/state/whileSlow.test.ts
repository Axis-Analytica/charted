import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { whileSlow } from "./whileSlow";

beforeEach(() => void vi.useFakeTimers());
afterEach(() => void vi.useRealTimers());

const takes = (ms: number, fails = false) => new Promise<string>((ok, no) => setTimeout(() => (fails ? no(new Error("full")) : ok("done")), ms));

it("shows slow work and not quick work", async () => {
  const seen: boolean[] = [];
  const watch = whileSlow((on) => seen.push(on), 400);
  const quick = watch(takes(100));
  await vi.advanceTimersByTimeAsync(1000);
  expect(await quick).toBe("done");
  expect(seen).not.toContain(true);

  const slow = watch(takes(2000));
  await vi.advanceTimersByTimeAsync(500);
  expect(seen.at(-1)).toBe(true);
  await vi.advanceTimersByTimeAsync(2000);
  await slow;
  expect(seen.at(-1)).toBe(false);
});

it("goes on until the last is over, also when one fails", async () => {
  let on = false;
  const watch = whileSlow((x) => (on = x), 400);
  const first = watch(takes(1000, true)).catch((e: Error) => e.message);
  const second = watch(takes(3000));
  await vi.advanceTimersByTimeAsync(1500);
  expect(await first).toBe("full");
  expect(on).toBe(true);
  await vi.advanceTimersByTimeAsync(2000);
  await second;
  expect(on).toBe(false);
});
