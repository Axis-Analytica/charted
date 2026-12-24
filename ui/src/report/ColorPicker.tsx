// The one way to choose a colour, wherever one is chosen: the report theme's colours and
// their shades, the colours used lately, any other by eye, by hex or off the screen, and
// back to the theme's own. It says so when the colour is hard to tell from what is behind it.
import { ChevronDown, Pipette, TriangleAlert } from "lucide-react";
import { useEffect, useMemo, useRef, useState } from "react";
import { Button as AriaButton, type Color, ColorArea, ColorSlider, ColorThumb, Dialog, DialogTrigger, parseColor, Popover, SliderTrack } from "react-aria-components";
import type { ReportTheme } from "../bridge/generated/ReportTheme";
import { parseHex } from "../design/color";
import { useLanguage, useT } from "../i18n";
import { useApp } from "../state/app";
import { useReportTheme } from "./Canvas";
import { type ColorCheck, needed, type PageColors, readHex, shade, SHADES, tooLow, useRecentColors } from "./colorChoice";
import { palette, token } from "./visuals/common";

/** Data colours offered beside the theme's background and text. */
const MAX_DATA = 8;

const themed = () => document.querySelector(".report-center .page") ?? document.documentElement;

/** The colours of the report's page as it is drawn now. */
export function pageColors(): PageColors {
  const el = themed();
  const page = token("--bg", el);
  return { page, card: token("--bg-raised", el) || page, text: token("--fg", el) };
}

/** The report theme's colours: its background, its text, its data colours. */
function themeColors(theme: ReportTheme | null): { background: string; text: string; data: string[] } {
  const json = (theme?.json ?? {}) as Record<string, unknown>;
  const { page, text } = pageColors();
  const own = (v: unknown, fallback: string) => (typeof v === "string" && readHex(v)) || readHex(fallback);
  return {
    background: own(json.background, page) ?? "#FFFFFF",
    text: own(json.foreground, text) ?? "#000000",
    data: palette(themed()).flatMap((c) => readHex(c) ?? []).slice(0, MAX_DATA),
  };
}

type EyeDropper = new () => { open(): Promise<{ sRGBHex: string }> };
/** Picking a colour off the screen: Chromium's web views have it, WebKit's do not. */
const eyeDropper = () => (window as unknown as { EyeDropper?: EyeDropper }).EyeDropper;

interface Props {
  label: string;
  /** Hex, or "" for the theme's own. */
  value: string;
  onChange(color: string): void;
  /** Several things with different colours. */
  mixed?: boolean;
  /** The name of having no colour of one's own; without it one must be chosen. */
  none?: string;
  check?: ColorCheck | null;
  /** Only the swatch, for a row of settings. */
  compact?: boolean;
}

export function ColorPicker({ label, value, onChange, mixed, none, check, compact }: Props) {
  const { t } = useT();
  const text = mixed ? t("Mixed") : value ? value.toUpperCase() : (none ?? "");
  return (
    <DialogTrigger>
      <AriaButton className={`color-button ${compact ? "is-compact" : ""}`} aria-label={`${label}: ${text}`}>
        <span className={`color-chip ${mixed ? "is-mixed" : value ? "" : "is-none"}`} style={value && !mixed ? { background: value } : undefined} />
        {!compact && (
          <>
            <span className={`color-text ${value && !mixed ? "mono" : ""}`}>{text}</span>
            <ChevronDown size={13} />
          </>
        )}
      </AriaButton>
      <Popover className="menu-popover color-popover" placement="bottom start" offset={4}>
        <Dialog className="color-dialog" aria-label={label}>
          {({ close }) => <Choices value={mixed ? "" : value} mixed={mixed} none={none} check={check} onChange={onChange} close={close} />}
        </Dialog>
      </Popover>
    </DialogTrigger>
  );
}

function Choices({ value, mixed, none, check, onChange, close }: Pick<Props, "value" | "mixed" | "none" | "check" | "onChange"> & { close(): void }) {
  const { t } = useT();
  const model = useApp((s) => s.state?.project?.model);
  const recent = useRecentColors((s) => s.list);
  const now = value.toUpperCase();
  const choose = (c: string) => {
    if (c !== now || mixed) onChange(c);
    close();
  };
  // The keyboard starts on the colour there is.
  const body = useRef<HTMLDivElement>(null);
  useEffect(() => {
    const el = body.current;
    (el?.querySelector<HTMLElement>('[aria-checked="true"], [aria-pressed="true"]') ?? el?.querySelector<HTMLElement>("button"))?.focus();
  }, []);
  return (
    <div ref={body} className="color-choices">
      {none !== undefined && (
        <button type="button" className={`color-none ${!value && !mixed ? "is-on" : ""}`} aria-pressed={!value && !mixed} onClick={() => choose("")}>
          <span className="color-chip is-none" />
          {none}
        </button>
      )}
      {model && <ThemeColors now={mixed ? "" : now} choose={choose} />}
      {recent.length > 0 && (
        <Swatches label={t("Recent colors")} columns={10} now={mixed ? "" : now} colors={recent.map((c) => ({ color: c, name: c }))} choose={choose} />
      )}
      <Custom value={value} check={check} onChange={onChange} close={close} />
    </div>
  );
}

function ThemeColors({ now, choose }: { now: string; choose(c: string): void }) {
  const { t } = useT();
  const model = useApp((s) => s.state!.project!.model);
  const theme = useReportTheme(model);
  const colors = useMemo(() => {
    const { background, text, data } = themeColors(theme);
    const base = [{ color: background, name: t("Background") }, { color: text, name: t("Text") }, ...data.map((color, i) => ({ color, name: t("Color %1", i + 1) }))];
    const named = (name: string, p: number) => (p > 0 ? t("%1, %2% lighter", name, p * 100) : p < 0 ? t("%1, %2% darker", name, -p * 100) : name);
    return { columns: base.length, all: SHADES.flatMap((p) => base.map((b) => ({ color: shade(b.color, p), name: named(b.name, p) }))) };
  }, [theme, t]);
  return <Swatches label={t("Theme colors")} columns={colors.columns} now={now} colors={colors.all} choose={choose} first />;
}

/** A grid of colours: one Tab stop, the arrow keys inside. */
function Swatches({ label, columns, now, colors, choose, first }: { label: string; columns: number; now: string; colors: { color: string; name: string }[]; choose(c: string): void; first?: boolean }) {
  const grid = useRef<HTMLDivElement>(null);
  // The same colour can be there twice (white is both a background and a shade of black).
  const on = colors.findIndex((c) => c.color === now);
  const [stop, setStop] = useState(Math.max(0, on));
  const at = Math.min(stop, colors.length - 1);
  const go = (i: number) => {
    if (i < 0 || i >= colors.length) return;
    setStop(i);
    (grid.current?.children[i] as HTMLElement | undefined)?.focus();
  };
  return (
    <section className="color-section">
      <h3>{label}</h3>
      <div
        ref={grid}
        role="radiogroup"
        aria-label={label}
        className={`color-grid ${first ? "is-theme" : ""}`}
        style={{ gridTemplateColumns: `repeat(${columns}, 18px)` }}
        onKeyDown={(e) => {
          const across = document.documentElement.dir === "rtl" ? -1 : 1;
          const by = { ArrowRight: across, ArrowLeft: -across, ArrowDown: columns, ArrowUp: -columns }[e.key];
          if (by !== undefined) go(at + by);
          else if (e.key === "Home") go(0);
          else if (e.key === "End") go(colors.length - 1);
          else return;
          e.preventDefault();
          e.stopPropagation();
        }}
      >
        {colors.map((c, i) => (
          <button key={i} type="button" role="radio" aria-checked={i === on} aria-label={c.name} title={c.name === c.color ? c.color : `${c.name} (${c.color})`} tabIndex={i === at ? 0 : -1} className="color-swatch" style={{ background: c.color }} onFocus={() => setStop(i)} onClick={() => choose(c.color)} />
        ))}
      </div>
    </section>
  );
}

const hsb = (hex: string) => parseColor(hex).toFormat("hsb");

/** Any colour: by eye, by number, or off the screen. */
function Custom({ value, check, onChange, close }: Pick<Props, "value" | "check" | "onChange"> & { close(): void }) {
  const { t } = useT();
  const given = readHex(value.slice(0, 7)) ?? "#808080";
  // Kept as hue, saturation and brightness: black has no hue in hex, and the slider
  // would jump back to red.
  const [color, setColor] = useState<Color>(() => hsb(given));
  const [text, setText] = useState(value ? given : "");
  const [bad, setBad] = useState(false);
  const hex = color.toString("hex").toUpperCase();
  const pending = useRef<{ timer: number; color: string } | null>(null);
  const change = useRef(onChange);
  change.current = onChange;

  useEffect(() => {
    if (pending.current) return;
    setColor((c) => (c.toString("hex").toUpperCase() === given ? c : hsb(given)));
    setText(value ? given : "");
    setBad(false);
  }, [value, given]);

  const commit = (c: string) => {
    if (pending.current) window.clearTimeout(pending.current.timer);
    pending.current = null;
    useRecentColors.getState().add(c);
    if (c !== value.toUpperCase()) change.current(c);
  };
  const latest = useRef(commit);
  latest.current = commit;
  // Dragging, and holding an arrow key, is one change: the colour it stops at.
  const soon = (c: string) => {
    if (pending.current) window.clearTimeout(pending.current.timer);
    pending.current = { color: c, timer: window.setTimeout(() => latest.current(c), 350) };
  };
  useEffect(() => () => void (pending.current && latest.current(pending.current.color)), []);

  const move = (c: Color) => {
    setColor(c);
    setText(c.toString("hex").toUpperCase());
    setBad(false);
  };
  const typed = (done: boolean) => {
    const c = readHex(text);
    if (!c) return setBad(text.trim() !== "" || done);
    if (c !== value.toUpperCase()) commit(c);
    if (done) close();
  };
  const Dropper = eyeDropper();
  return (
    <section className="color-section">
      <h3>{t("Another color")}</h3>
      <ColorArea className="color-area" colorSpace="hsb" xChannel="saturation" yChannel="brightness" value={color} onChange={move} onChangeEnd={(c) => soon(c.toString("hex").toUpperCase())}>
        <ColorThumb className="color-thumb" />
      </ColorArea>
      <ColorSlider className="color-slider" aria-label={t("Hue")} channel="hue" colorSpace="hsb" value={color} onChange={move} onChangeEnd={(c) => soon(c.toString("hex").toUpperCase())}>
        <SliderTrack className="color-track">
          <ColorThumb className="color-thumb" />
        </SliderTrack>
      </ColorSlider>
      <div className="color-entry">
        <span className="color-chip" style={{ background: hex }} />
        <input
          className="input mono"
          dir="ltr"
          aria-label={t("Hex color")}
          aria-invalid={bad || undefined}
          spellCheck={false}
          maxLength={9}
          placeholder="#118DFF"
          value={text}
          onChange={(e) => {
            setText(e.target.value);
            setBad(false);
            const c = readHex(e.target.value);
            if (c) setColor(hsb(c));
          }}
          onBlur={() => !pending.current && typed(false)}
          onKeyDown={(e) => {
            if (e.key !== "Enter") return;
            e.preventDefault();
            typed(true);
          }}
        />
        {Dropper && (
          <button
            type="button"
            className="color-dropper"
            aria-label={t("Pick a color from the screen")}
            title={t("Pick a color from the screen")}
            onClick={async () => {
              try {
                const c = readHex((await new Dropper().open()).sRGBHex);
                if (c) commit(c);
              } catch {
                // Escape: nothing was picked.
              }
            }}
          >
            <Pipette size={14} />
          </button>
        )}
      </div>
      {bad && <p className="color-warning">{t("A color is written with 3 or 6 hex digits, such as #118DFF.")}</p>}
      <ColorWarning color={readHex(text) ? hex : ""} check={check} />
    </section>
  );
}

/** Says that a colour is hard to tell from what is behind it, if it is. */
export function ColorWarning({ color, check }: { color: string; check?: ColorCheck | null }) {
  const { t } = useT();
  const locale = useLanguage((s) => s.locale);
  const low = tooLow(color, check);
  if (low === null || !check) return null;
  const n = (v: number) => new Intl.NumberFormat(locale, { maximumFractionDigits: 1 }).format(v);
  const least = n(needed(check.as));
  return (
    <p className="color-warning" role="status">
      <TriangleAlert size={13} />
      {check.as === "text"
        ? t("Hard to read on its background: contrast %1, text needs %2.", n(low), least)
        : check.as === "under"
          ? t("The text on it is hard to read: contrast %1, text needs %2.", n(low), least)
          : t("Hard to see on its background: contrast %1, it needs %2.", n(low), least)}
    </p>
  );
}

/** The most telling of several checks (one for each selected visual). */
export function strictest(color: string, checks: (ColorCheck | null)[]): ColorCheck | null {
  let worst: { check: ColorCheck; low: number } | null = null;
  for (const check of checks) {
    const low = tooLow(color, check);
    if (check && low !== null && (!worst || low < worst.low)) worst = { check, low };
  }
  return worst?.check ?? checks.find((c) => c && parseHex(c.against)) ?? null;
}

/** A colour setting with its name, in a pane. */
export function ColorField({ label, value, onChange, mixed, check }: { label: string; value: string; onChange(c: string): void; mixed?: boolean; check?: ColorCheck | null }) {
  const { t } = useT();
  return (
    <div className="field">
      <span className="field-label">{label}</span>
      <ColorPicker label={label} value={value} mixed={mixed} none={t("Theme default")} check={check} onChange={onChange} />
      {!mixed && value && <ColorWarning color={value} check={check} />}
    </div>
  );
}
