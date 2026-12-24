// What a page is drawn on: its background, and the wallpaper around it that shows
// through where the background is transparent. The settings can come from an imported
// file, so only a hex colour and a picture held in the project itself are drawn: an
// address would be a request to someone else's server.
import type { CSSProperties } from "react";
import type { Backdrop } from "../bridge/generated/Backdrop";
import type { Page } from "../bridge/generated/Page";

const IMAGE = /^data:image\/[a-z.+-]+;base64,[A-Za-z0-9+/=]+$/;
const COLOR = /^#(?:[0-9a-f]{3}|[0-9a-f]{6}|[0-9a-f]{8})$/i;

const color = (b?: Backdrop) => (b?.color && COLOR.test(b.color) ? b.color : undefined);
/** A picture as a CSS value, if it is one held in the project. */
export const cssImage = (src?: string) => (src && IMAGE.test(src) ? `url("${src}")` : undefined);
const image = (b?: Backdrop) => cssImage(b?.image);
const opacity = (b: Backdrop) => 1 - Math.min(100, Math.max(0, Number(b.transparency) || 0)) / 100;
export const cssFit = (fit?: string) => (fit === "cover" ? "cover" : fit === "none" ? "auto" : "contain");
const size = (b: Backdrop) => cssFit(b.fit);

/** A colour with some of what is behind it. */
export const clear = (color: string, percent: number) => (percent ? `color-mix(in srgb, ${color} ${100 - percent}%, transparent)` : color);

export const shows = (b?: Backdrop) => !!b && (!!color(b) || !!image(b)) && opacity(b) > 0;

/** The wallpaper as a surface of its own: over white, as Power BI has it. */
export function wallpaperStyle(b?: Backdrop): CSSProperties | undefined {
  if (!b || !shows(b)) return undefined;
  // One element can't have a see-through picture: white over it does the same.
  const veil = `rgb(255 255 255 / ${1 - opacity(b)})`;
  const layers = [`linear-gradient(${veil}, ${veil})`, image(b)].filter(Boolean);
  return {
    backgroundColor: color(b) ?? "#ffffff",
    backgroundImage: layers.join(", "),
    backgroundSize: `auto, ${size(b)}`,
    backgroundPosition: "center",
    backgroundRepeat: "no-repeat",
  };
}

/** The page's background, under its visuals. */
export function PageBackground({ page }: { page: Page }) {
  const b = page.background;
  if (!b || !shows(b)) return null;
  return (
    <div
      className="page-backdrop"
      aria-hidden
      style={{ backgroundColor: color(b), backgroundImage: image(b), backgroundSize: size(b), opacity: opacity(b) }}
    />
  );
}
