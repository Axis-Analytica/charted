// A small, safe markdown renderer for the agent's replies and report text boxes. It
// builds React nodes (never HTML strings), so text can't inject markup. The subset:
// paragraphs and line breaks, # to ### headings, - and 1. lists, **bold**, *italic*
// (or _italic_), ~~struck~~, `code` and [links](https://…), with \ to escape a marker.
// In a report's text boxes, [text]{color=#C00000 size=24 font="Georgia"} has a look of its
// own (sizes in pixels); `crates/tmdl/src/pbir/text.rs` reads and writes the same marks.
// Links show their address on hover; they don't open (charted opens no web pages but
// its own).
import { type CSSProperties, Fragment, type ReactNode } from "react";
import { textFont } from "../design/fontNames";

export type Inline =
  | { kind: "text"; text: string }
  | { kind: "code"; text: string }
  | { kind: "bold" | "italic" | "strike"; children: Inline[] }
  | { kind: "link"; url: string; children: Inline[] }
  | { kind: "styled"; color?: string; size?: number; font?: string; children: Inline[] };

export type Block =
  | { kind: "paragraph"; lines: Inline[][] }
  | { kind: "heading"; level: 1 | 2 | 3; children: Inline[] }
  | { kind: "list"; ordered: boolean; items: Inline[][] };

const MARKS: { open: string; kind: "bold" | "italic" | "strike" }[] = [
  { open: "**", kind: "bold" },
  { open: "__", kind: "bold" },
  { open: "~~", kind: "strike" },
  { open: "*", kind: "italic" },
  { open: "_", kind: "italic" },
];

/** How deep marks are read inside each other. */
const DEPTH = 20;
/** A longer line is shown as it is. Looking for where marks end takes time by the square of
 * a line's length: one of 100,000 brackets, in a report from someone else, took seconds
 * each time its page was drawn. */
const LONGEST = 10_000;
const STYLE = /^\{((?:color|size|font)=[^}]*)\}/;
const ATTRIBUTE = /^(?:color=(#(?:[\da-f]{8}|[\da-f]{6}|[\da-f]{3}))|size=(\d+(?:\.\d*)?|\.\d+)|font="([^"]*)")(?: (?=\S)|$)/i;

/** What `{color=… size=… font="…"}` says, or null when that isn't what it is. */
function styleOf(s: string): { color?: string; size?: number; font?: string } | null {
  const out: { color?: string; size?: number; font?: string } = {};
  for (let rest = s; rest; ) {
    const m = ATTRIBUTE.exec(rest);
    if (!m) return null;
    if (m[1]) out.color = m[1];
    else if (m[2]) {
      const size = Number(m[2]);
      if (!(size > 0)) return null;
      out.size = Math.min(400, Math.max(4, size));
    } else if (m[3]) out.font = m[3];
    rest = rest.slice(m[0].length);
  }
  return out;
}

/** Inline markup: emphasis nests; an unclosed marker is plain text. */
export function parseInline(s: string, depth = 0): Inline[] {
  if (s.length > LONGEST) return [{ kind: "text", text: s }];
  const out: Inline[] = [];
  let text = "";
  const flush = () => {
    if (text) out.push({ kind: "text", text });
    text = "";
  };
  let i = 0;
  while (i < s.length) {
    const c = s[i];
    if (c === "\\" && i + 1 < s.length && /[\\`*_~[\]()#-]/.test(s[i + 1] ?? "")) {
      text += s[i + 1];
      i += 2;
      continue;
    }
    if (c === "`") {
      const end = s.indexOf("`", i + 1);
      if (end > i + 1) {
        flush();
        out.push({ kind: "code", text: s.slice(i + 1, end) });
        i = end + 1;
        continue;
      }
    }
    if (c === "[" && depth < DEPTH) {
      const close = closing(s, i + 1);
      const m = close > 0 ? /^\(([^)\s]+)\)/.exec(s.slice(close + 1)) : null;
      if (m) {
        flush();
        out.push({ kind: "link", url: m[1] ?? "", children: parseInline(s.slice(i + 1, close), depth + 1) });
        i = close + 1 + m[0].length;
        continue;
      }
      const styled = close > 0 ? STYLE.exec(s.slice(close + 1, close + 401)) : null;
      const style = styled ? styleOf(styled[1] ?? "") : null;
      if (styled && style) {
        flush();
        out.push({ kind: "styled", ...style, children: parseInline(s.slice(i + 1, close), depth + 1) });
        i = close + 1 + styled[0].length;
        continue;
      }
    }
    const mark = MARKS.find((m) => s.startsWith(m.open, i));
    // _ inside a word (snake_case) isn't emphasis.
    const wordy = mark?.open[0] === "_" && i > 0 && /\w/.test(s[i - 1] ?? "");
    if (mark && depth < DEPTH && !wordy && i + mark.open.length < s.length && s[i + mark.open.length] !== " ") {
      const end = closer(s, i + mark.open.length, mark.open);
      if (end > 0) {
        flush();
        out.push({ kind: mark.kind, children: parseInline(s.slice(i + mark.open.length, end), depth + 1) });
        i = end + mark.open.length;
        continue;
      }
    }
    text += c;
    i++;
  }
  flush();
  return out;
}

/** Where the bracket just opened closes, past those inside it. */
function closing(s: string, from: number): number {
  let open = 0;
  for (let i = from; i < s.length; i++) {
    if (s[i] === "\\") i++;
    else if (s[i] === "[") open++;
    else if (s[i] === "]" && open-- === 0) return i;
  }
  return -1;
}

/** The end of an emphasis run: the marker again, not after a space, and (for a single *
 * or _) not the start of a double one. */
function closer(s: string, from: number, open: string): number {
  for (let i = from; i < s.length; i++) {
    if (s[i] === "\\") {
      i++;
      continue;
    }
    if (s[i] === "`") {
      const end = s.indexOf("`", i + 1);
      if (end > 0) i = end;
      continue;
    }
    if (!s.startsWith(open, i) || s[i - 1] === " ") continue;
    // "***": a double marker closes on the last two, after the single one inside.
    if (open.length === 2 && s[i + 2] === open[0]) continue;
    if (open.length === 1 && s[i + 1] === open) {
      i++;
      continue;
    }
    if (open === "_" && /\w/.test(s[i + 1] ?? "")) continue;
    return i;
  }
  return -1;
}

const ITEM = /^\s{0,3}(?:([-*+])|(\d{1,3})[.)])\s+(.*)$/;

export function parseBlocks(src: string): Block[] {
  const blocks: Block[] = [];
  let para: Inline[][] = [];
  let list: { ordered: boolean; items: Inline[][] } | null = null;
  const end = () => {
    if (para.length) blocks.push({ kind: "paragraph", lines: para });
    if (list) blocks.push({ kind: "list", ...list });
    para = [];
    list = null;
  };
  for (const line of src.replace(/\r\n?/g, "\n").split("\n")) {
    const h = /^(#{1,3})\s+(.*)$/.exec(line);
    const item = ITEM.exec(line);
    if (!line.trim()) end();
    else if (h) {
      end();
      blocks.push({ kind: "heading", level: (h[1] ?? "#").length as 1 | 2 | 3, children: parseInline((h[2] ?? "").trim()) });
    } else if (item) {
      const ordered = !item[1];
      if (para.length || (list && list.ordered !== ordered)) end();
      list ??= { ordered, items: [] };
      list.items.push(parseInline(item[3] ?? ""));
    } else if (list && /^\s{2,}\S/.test(line)) {
      // An indented line continues the item above.
      list.items[list.items.length - 1]?.push({ kind: "text", text: " " }, ...parseInline(line.trim()));
    } else {
      if (list) end();
      para.push(parseInline(line));
    }
  }
  end();
  return blocks;
}

/** How much larger than the text the headings of a text box are (as in report.css). */
const HEADINGS = { 1: 1.75, 2: 1.4, 3: 1.15 };

/** `px` is the size of the text around, when text can have a look of its own. Sizes are
 * drawn relative to it, so they shrink with a box whose text doesn't fit. */
function inlines(xs: Inline[], px?: number): ReactNode {
  return xs.map((x, i) => {
    switch (x.kind) {
      case "text":
        return <Fragment key={i}>{x.text}</Fragment>;
      case "code":
        return <code key={i}>{x.text}</code>;
      case "bold":
        return <strong key={i}>{inlines(x.children, px)}</strong>;
      case "italic":
        return <em key={i}>{inlines(x.children, px)}</em>;
      case "strike":
        return <s key={i}>{inlines(x.children, px)}</s>;
      case "link":
        return (
          <span key={i} className="md-link" title={x.url}>
            {inlines(x.children, px)}
          </span>
        );
      case "styled": {
        if (!px) return <Fragment key={i}>{inlines(x.children)}</Fragment>;
        const style: CSSProperties = { color: x.color, fontFamily: textFont(x.font), fontSize: x.size ? `${x.size / px}em` : undefined };
        return (
          <span key={i} className="md-styled" style={style}>
            {inlines(x.children, x.size ?? px)}
          </span>
        );
      }
    }
  });
}

/** `size` is the text's own size in pixels: with it, text can say a color, size and font of
 * its own. */
export function Markdown({ text, className, size }: { text: string; className?: string; size?: number }) {
  return (
    <div className={className ? `md ${className}` : "md"}>
      {parseBlocks(text).map((b, i) => {
        if (b.kind === "heading") {
          const H = `h${b.level}` as "h1" | "h2" | "h3";
          return <H key={i}>{inlines(b.children, size && size * HEADINGS[b.level])}</H>;
        }
        if (b.kind === "list") {
          const L = b.ordered ? "ol" : "ul";
          return (
            <L key={i}>
              {b.items.map((it, j) => (
                <li key={j}>{inlines(it, size)}</li>
              ))}
            </L>
          );
        }
        return (
          <p key={i}>
            {b.lines.map((l, j) => (
              <Fragment key={j}>
                {j > 0 && <br />}
                {inlines(l, size)}
              </Fragment>
            ))}
          </p>
        );
      })}
    </div>
  );
}
