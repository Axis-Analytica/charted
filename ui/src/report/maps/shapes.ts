// The shapes the map draws, flattened. Each area is read once, when a map first needs it,
// and kept: what comes out is already projected, so that places with coordinates and the
// shapes under them go through the same sums.
import * as echarts from "echarts/core";
import type { Area } from "./places";

export type XY = [number, number];
type Ring = number[];
interface Packed {
  c: string;
  g: Ring[][];
}

export interface Shape {
  code: string;
  /** Polygons of rings, in degrees. */
  polygons: XY[][][];
  /** The middle of its largest part, and that part's box, projected. */
  middle: XY;
  box: Box;
}
/** Left, bottom, right, top. */
export type Box = [number, number, number, number];

export interface Shapes {
  /** The name it is registered under with the charts. */
  map: string;
  project(lon: number, lat: number): XY;
  shapes: Map<string, Shape>;
  box: Box;
}

const FILES: Record<Area, () => Promise<{ default: unknown }>> = {
  world: () => import("./world.json"),
  US: () => import("./US.json"),
  AU: () => import("./AU.json"),
  BR: () => import("./BR.json"),
  CA: () => import("./CA.json"),
  CN: () => import("./CN.json"),
  ID: () => import("./ID.json"),
  IN: () => import("./IN.json"),
  RU: () => import("./RU.json"),
  ZA: () => import("./ZA.json"),
};

const RAD = Math.PI / 180;

/** Equal Earth (Šavrič, Patterson and Jenny, 2018): countries keep their true sizes. */
function equalEarth(lon: number, lat: number): XY {
  const t = Math.asin((Math.sqrt(3) / 2) * Math.sin(lat * RAD));
  const [t2, t6] = [t * t, t ** 6];
  const x = (2 * Math.sqrt(3) * lon * RAD * Math.cos(t)) / (3 * (9 * 0.003796 * t6 * t2 + 7 * 0.000893 * t6 + 3 * -0.081106 * t2 + 1.340264));
  const y = t * (1.340264 - 0.081106 * t2 + t6 * (0.000893 + 0.003796 * t2));
  return [x * 100, y * 100];
}

/** Albers' equal-area conic between two parallels, or the cylindrical one where the two
 * lie either side of the equator and the cone has no point. */
function albers(south: number, north: number, lon0: number): (lon: number, lat: number) => XY {
  const [a, b] = [Math.sin(south * RAD), Math.sin(north * RAD)];
  const n = (a + b) / 2;
  if (Math.abs(n) < 0.1) {
    const k = Math.cos(((Math.abs(south) + Math.abs(north)) / 2) * RAD);
    return (lon, lat) => [(lon - lon0) * RAD * k * 100, (Math.sin(lat * RAD) / k) * 100];
  }
  const c = 1 - a * a + 2 * n * a;
  const r = (lat: number) => Math.sqrt(Math.max(0, c - 2 * n * Math.sin(lat * RAD))) / n;
  const r0 = r((south + north) / 2);
  return (lon, lat) => {
    const t = n * (lon - lon0) * RAD;
    return [r(lat) * Math.sin(t) * 100, (r0 - r(lat) * Math.cos(t)) * 100];
  };
}

/** The United States with Alaska, at about a third of its size, and Hawaii below the rest. */
function states(): (lon: number, lat: number) => XY {
  const main = albers(29.5, 45.5, -96);
  const alaska = albers(55, 65, -154);
  const hawaii = albers(8, 18, -157);
  return (lon, lat) => {
    const west = lon > 0 ? lon - 360 : lon;
    if (lat > 50) {
      const [x, y] = alaska(west, lat);
      return [x * 0.35 - 31, y * 0.35 - 19];
    }
    if (west < -140) {
      const [x, y] = hawaii(west, lat);
      return [x - 17, y - 34];
    }
    return main(west, lat);
  };
}

const PROJECT: Record<Area, (lon: number, lat: number) => XY> = {
  world: equalEarth,
  US: states(),
  AU: albers(-36, -18, 134),
  BR: albers(-27, -2, -54),
  CA: albers(50, 70, -96),
  CN: albers(25, 47, 105),
  ID: albers(-8, 3, 118),
  IN: albers(12, 32, 82),
  // Past 180 degrees Russia goes on.
  RU: ((p) => (lon: number, lat: number) => p(lon < 0 ? lon + 360 : lon, lat))(albers(52, 64, 100)),
  ZA: albers(-33, -24, 25),
};

function unpack(ring: Ring): XY[] {
  const out: XY[] = [];
  let [x, y] = [0, 0];
  for (let i = 0; i < ring.length; i += 2) {
    x += ring[i]!;
    y += ring[i + 1]!;
    out.push([x / 100, y / 100]);
  }
  return out;
}

const boxOf = (points: XY[]): Box => points.reduce<Box>((b, [x, y]) => [Math.min(b[0], x), Math.min(b[1], y), Math.max(b[2], x), Math.max(b[3], y)], [Infinity, Infinity, -Infinity, -Infinity]);
export const join = (boxes: Box[]): Box => boxes.reduce<Box>((a, b) => [Math.min(a[0], b[0]), Math.min(a[1], b[1]), Math.max(a[2], b[2]), Math.max(a[3], b[3])], [Infinity, Infinity, -Infinity, -Infinity]);

/** Twice a ring's area, and its centre. */
function centre(ring: XY[]): { area: number; at: XY } {
  let [area, cx, cy] = [0, 0, 0];
  for (let i = 0; i < ring.length; i++) {
    const [[x1, y1], [x2, y2]] = [ring[i]!, ring[(i + 1) % ring.length]!];
    const f = x1 * y2 - x2 * y1;
    area += f;
    cx += (x1 + x2) * f;
    cy += (y1 + y2) * f;
  }
  return { area: Math.abs(area), at: area ? [cx / (3 * area), cy / (3 * area)] : ring[0]! };
}

const loaded = new Map<Area, Promise<Shapes>>();

/** An area's shapes. */
export function loadShapes(area: Area): Promise<Shapes> {
  let p = loaded.get(area);
  if (!p) {
    p = FILES[area]().then((m) => build(area, m.default as Packed[]));
    // One that couldn't be read is asked for again.
    p.catch(() => loaded.delete(area));
    loaded.set(area, p);
  }
  return p;
}

function build(area: Area, packed: Packed[]): Shapes {
  const project = PROJECT[area];
  const shapes = new Map<string, Shape>();
  const features = packed.map(({ c, g }) => {
    const polygons = g.map((p) => p.map(unpack));
    const drawn = polygons.map((p) => p.map((r) => r.map(([x, y]) => project(x, y))));
    const parts = drawn.map((p) => ({ ring: p[0]!, ...centre(p[0]!) }));
    const main = parts.reduce((a, b) => (b.area > a.area ? b : a));
    shapes.set(c, { code: c, polygons, middle: main.at, box: boxOf(main.ring) });
    return { type: "Feature", properties: { name: c }, geometry: { type: "MultiPolygon", coordinates: drawn } };
  });
  const map = `charted-${area}`;
  echarts.registerMap(map, { geoJSON: { type: "FeatureCollection", features } } as unknown as Parameters<typeof echarts.registerMap>[1]);
  return { map, project, shapes, box: boxOf(features.flatMap((f) => f.geometry.coordinates.flatMap((p) => p[0]!))) };
}

function inRing([x, y]: XY, ring: XY[]): boolean {
  let is = false;
  for (let i = 0, j = ring.length - 1; i < ring.length; j = i++) {
    const [[a, b], [c, d]] = [ring[i]!, ring[j]!];
    if (b > y !== d > y && x < ((c - a) * (y - b)) / (d - b) + a) is = !is;
  }
  return is;
}

/** The country most of these points (longitude, latitude) are in, when nearly all that are
 * on land are in one. */
export function countryOf(points: XY[], world: Shapes): string | null {
  const step = Math.max(1, Math.floor(points.length / 300));
  const count = new Map<string, number>();
  let land = 0;
  for (let i = 0; i < points.length; i += step) {
    for (const s of world.shapes.values()) {
      if (!s.polygons.some((p) => inRing(points[i]!, p[0]!))) continue;
      count.set(s.code, (count.get(s.code) ?? 0) + 1);
      land++;
      break;
    }
  }
  const [most] = [...count].sort((a, b) => b[1] - a[1]);
  return most && most[1] >= land * 0.95 ? most[0] : null;
}
