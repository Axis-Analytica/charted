// charted's mark: a pair of axes that cross, and a point plotted between them. Small sizes
// have a heavier drawing. The same shapes are in pkgbuild/charted.svg (the app icon) and,
// for the website, in site/build.mjs and site/public/img/mark.svg: change them together.
const FINE = {
  axes: "M7.6 5.90V20.5M3.50 16.4H18.10",
  heads: "M7.6 2.35L10.35 6.2H4.85ZM21.65 16.4L17.80 19.15V13.65Z",
  stroke: 2.3,
  dot: [15.4, 8.9, 2.75],
} as const;
const HEAVY = {
  axes: "M7.6 5.70V20.6M3.40 16.4H18.30",
  heads: "M7.6 1.85L10.90 6.0H4.30ZM22.15 16.4L18.00 19.70V13.10Z",
  stroke: 2.8,
  dot: [15.6, 8.5, 3.2],
} as const;

export function Mark({ size, className }: { size: number; className?: string }) {
  const m = size < 24 ? HEAVY : FINE;
  const [cx, cy, r] = m.dot;
  return (
    <svg className={`mark ${className ?? ""}`} viewBox="0 0 24 24" width={size} height={size} aria-hidden="true">
      <path className="mark-axes" d={m.axes} fill="none" strokeWidth={m.stroke} strokeLinecap="round" />
      <path className="mark-axes mark-heads" d={m.heads} strokeWidth={0.9} strokeLinejoin="round" />
      <circle className="mark-dot" cx={cx} cy={cy} r={r} />
    </svg>
  );
}
