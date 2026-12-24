import { describe, expect, it } from "vitest";
import { clampZoom, fitScale, MAX_ZOOM, MIN_ZOOM, nextStop, useZoom, wheelFactor } from "./zoom";

describe("zoom", () => {
  it("steps to the next stop, from between two as well", () => {
    expect(nextStop(1, 1)).toBe(1.1);
    expect(nextStop(1, -1)).toBe(0.9);
    expect(nextStop(0.63, 1)).toBe(0.67);
    expect(nextStop(0.63, -1)).toBe(0.5);
    // A hair off a stop is on it.
    expect(nextStop(0.998, 1)).toBe(1.1);
    expect(nextStop(MAX_ZOOM, 1)).toBe(MAX_ZOOM);
    expect(nextStop(MIN_ZOOM, -1)).toBe(MIN_ZOOM);
  });
  it("stays within its limits", () => {
    expect(clampZoom(0.01)).toBe(MIN_ZOOM);
    expect(clampZoom(9)).toBe(MAX_ZOOM);
  });
  it("takes a wheel's large steps and a pinch's small ones, there and back", () => {
    const pinch = wheelFactor({ deltaY: -2, deltaMode: 0 });
    const notch = wheelFactor({ deltaY: -120, deltaMode: 0 });
    expect(pinch).toBeGreaterThan(1);
    expect(pinch).toBeLessThan(1.03);
    expect(notch).toBeLessThan(1.3);
    expect(notch * wheelFactor({ deltaY: 120, deltaMode: 0 })).toBeCloseTo(1);
    // Lines, as Firefox and some mice count.
    expect(wheelFactor({ deltaY: 1, deltaMode: 1 })).toBeLessThan(0.9);
  });
  it("fits a page, and a long one to its width", () => {
    expect(fitScale({ width: 1280, height: 720 }, { width: 640, height: 1000 })).toBe(0.5);
    expect(fitScale({ width: 1280, height: 720 }, { width: 2560, height: 720 })).toBe(1);
    expect(fitScale({ width: 1280, height: 3000 }, { width: 1280, height: 720 })).toBe(1);
  });
  it("keeps each view's own, until another project opens", () => {
    const z = useZoom.getState();
    z.openProject("a");
    z.setZoom(1, 2);
    expect(useZoom.getState().zoom).toEqual(["fit", 2]);
    z.openProject("a");
    expect(useZoom.getState().zoom).toEqual(["fit", 2]);
    z.openProject("b");
    expect(useZoom.getState().zoom).toEqual(["fit", "fit"]);
  });
});
