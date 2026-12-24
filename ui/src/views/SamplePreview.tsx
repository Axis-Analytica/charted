// A miniature of the sample's opening page (*Sales overview*: crates/core/src/sample.rs
// lays it out on a 1280 by 720 page; this is that layout at a quarter of the size). It
// is drawn, not a picture: it takes its colours from the app theme's page, card and
// chart tokens, so it matches whatever theme is on and ships no image.
const W = 320;
const LEFT = 6;
const WIDTH = 308;
const GAP = 3;
const QUARTER = (WIDTH - 3 * GAP) / 4;
const WIDE = 185.5;
const NARROW = WIDTH - GAP - WIDE;

// A year of sales and the year before, as the sample's seasons run.
const THIS = [38, 34, 44, 52, 61, 70, 66, 72, 58, 50, 64, 86];
const LAST = [31, 30, 37, 45, 50, 60, 59, 61, 52, 44, 53, 71];

function line(values: number[], x: number, y: number, w: number, h: number): string {
  return values.map((v, i) => `${(x + (i * w) / (values.length - 1)).toFixed(1)},${(y + h - (v / 90) * h).toFixed(1)}`).join(" ");
}

/** An arc of the donut from `a` to `b` (turns, clockwise from the top). */
function arc(cx: number, cy: number, r: number, a: number, b: number): string {
  const at = (turn: number) => [cx + r * Math.sin(turn * 2 * Math.PI), cy - r * Math.cos(turn * 2 * Math.PI)];
  const [x1, y1] = at(a);
  const [x2, y2] = at(b);
  return `M${x1!.toFixed(2)} ${y1!.toFixed(2)}A${r} ${r} 0 ${b - a > 0.5 ? 1 : 0} 1 ${x2!.toFixed(2)} ${y2!.toFixed(2)}`;
}

export function SamplePreview() {
  const frame = { fill: "none", stroke: "var(--border)", strokeWidth: 0.6 };
  const shares = [0.34, 0.27, 0.22, 0.17];
  let turn = 0;
  return (
    // The picture reads the same in every direction of writing: it is a report page.
    <svg className="sample-preview" viewBox={`0 0 ${W} 180`} role="img" aria-hidden direction="ltr">
      <rect width={W} height={180} rx={4} fill="var(--bg-page)" />
      {/* Header and the three slicers */}
      <rect x={LEFT} y={7} width={64} height={5} rx={1.5} fill="var(--fg-strong)" />
      <rect x={LEFT} y={15.5} width={112} height={2.6} rx={1.3} fill="var(--fg-faint)" opacity={0.7} />
      {[0, 1, 2].map((i) => {
        const x = LEFT + WIDTH - (3 - i) * 43 - (2 - i) * GAP;
        return (
          <g key={i}>
            <rect x={x} y={8} width={43} height={11} rx={2.5} fill="var(--bg-card)" stroke="var(--border)" strokeWidth={0.6} />
            <rect x={x + 4} y={12.2} width={i === 0 ? 12 : 20} height={2.6} rx={1.3} fill="var(--fg-muted)" />
            <path d={`M${x + 35} ${12.5}l2 2 2-2`} fill="none" stroke="var(--fg-faint)" strokeWidth={0.8} />
          </g>
        );
      })}
      {/* Four headline cards, each with its change on last year */}
      {[0, 1, 2, 3].map((i) => {
        const x = LEFT + i * (QUARTER + GAP);
        return (
          <g key={i}>
            <rect x={x} y={24} width={QUARTER} height={23} rx={3} fill="var(--bg-card)" />
            <rect x={x + 5} y={28.5} width={[18, 13, 21, 28][i]} height={2.4} rx={1.2} fill="var(--fg-muted)" opacity={0.8} />
            <rect x={x + 43} y={28.5} width={18} height={2.4} rx={1.2} fill="var(--fg-faint)" opacity={0.7} />
            <line x1={x + 3} x2={x + QUARTER - 3} y1={33.3} y2={33.3} stroke="var(--border-strong)" strokeWidth={0.5} />
            <rect x={x + 5} y={37} width={[24, 18, 21, 26][i]} height={5.5} rx={1.5} fill="var(--fg-strong)" />
            <rect x={x + 43} y={37} width={[20, 20, 24, 19][i]} height={5.5} rx={1.5} fill={i > 1 ? "var(--danger)" : "var(--success)"} />
          </g>
        );
      })}
      {/* Sales by month against the year before */}
      <rect x={LEFT} y={50} width={WIDE} height={63} rx={3} {...frame} />
      <rect x={LEFT + 5} y={54.5} width={38} height={2.8} rx={1.4} fill="var(--fg)" opacity={0.85} />
      {[0, 1, 2].map((i) => (
        <line key={i} x1={LEFT + 6} x2={LEFT + WIDE - 6} y1={69 + i * 13} y2={69 + i * 13} stroke="var(--border)" strokeWidth={0.4} />
      ))}
      <polyline points={line(LAST, LEFT + 8, 63, WIDE - 16, 44)} fill="none" stroke="var(--fg-faint)" strokeWidth={1.3} strokeLinejoin="round" strokeLinecap="round" />
      <polyline points={line(THIS, LEFT + 8, 63, WIDE - 16, 44)} fill="none" stroke="var(--chart-1)" strokeWidth={1.6} strokeLinejoin="round" strokeLinecap="round" />
      {/* Sales by category */}
      <g transform={`translate(${LEFT + WIDE + GAP} 50)`}>
        <rect width={NARROW} height={63} rx={3} {...frame} />
        <rect x={5} y={4.5} width={44} height={2.8} rx={1.4} fill="var(--fg)" opacity={0.85} />
        {[86, 64, 52, 37, 24].map((v, i) => (
          <g key={i}>
            <rect x={5} y={14.5 + i * 8.6} width={18} height={2.4} rx={1.2} fill="var(--fg-faint)" opacity={0.7} />
            <rect x={27} y={13 + i * 8.6} width={(v / 100) * (NARROW - 34)} height={5.4} rx={1.4} fill="var(--chart-1)" />
          </g>
        ))}
      </g>
      {/* Sales by region */}
      <g transform={`translate(${LEFT} 116)`}>
        <rect width={NARROW} height={58} rx={3} {...frame} />
        <rect x={5} y={4.5} width={40} height={2.8} rx={1.4} fill="var(--fg)" opacity={0.85} />
        {shares.map((s, i) => {
          const d = arc(40, 33, 15, turn + 0.006, turn + s - 0.006);
          turn += s;
          return <path key={i} d={d} fill="none" stroke={`var(--chart-${i + 1})`} strokeWidth={7} />;
        })}
        {shares.map((_, i) => (
          <g key={i}>
            <circle cx={74} cy={21 + i * 8} r={1.8} fill={`var(--chart-${i + 1})`} />
            <rect x={79} y={19.8 + i * 8} width={[24, 30, 20, 26][i]} height={2.4} rx={1.2} fill="var(--fg-faint)" opacity={0.7} />
          </g>
        ))}
      </g>
      {/* Top products */}
      <g transform={`translate(${LEFT + NARROW + GAP} 116)`}>
        <rect width={WIDE} height={58} rx={3} {...frame} />
        <rect x={5} y={4.5} width={34} height={2.8} rx={1.4} fill="var(--fg)" opacity={0.85} />
        <line x1={5} x2={WIDE - 5} y1={17.5} y2={17.5} stroke="var(--border-strong)" strokeWidth={0.5} />
        {[0, 1, 2, 3, 4].map((r) => (
          <g key={r}>
            <rect x={5} y={21.5 + r * 6.8} width={[58, 46, 64, 40, 52][r]} height={2.4} rx={1.2} fill="var(--fg-muted)" opacity={0.75} />
            <rect x={96} y={21.5 + r * 6.8} width={22} height={2.4} rx={1.2} fill="var(--fg-faint)" opacity={0.6} />
            <rect x={WIDE - 5 - [30, 27, 24, 20, 17][r]!} y={21.5 + r * 6.8} width={[30, 27, 24, 20, 17][r]} height={2.4} rx={1.2} fill="var(--fg-muted)" opacity={0.75} />
          </g>
        ))}
      </g>
    </svg>
  );
}
