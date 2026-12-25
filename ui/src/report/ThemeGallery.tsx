// The theme gallery: every theme as a card (a miniature of charted drawn in the theme's
// own colours over a strip of its chart colours), in two groups. "App theme" restyles
// charted itself for this user, and with it every report that has no theme of its own;
// "This report" pins a theme to the open report (saved with it, and exported to Power
// BI), imports a Power BI theme file or opens the editor. Pointing at a card, or moving
// the keyboard focus to it, previews it live; leaving puts the current look back.
import { Check, FileUp, SlidersHorizontal } from "lucide-react";
import { type KeyboardEvent, type ReactNode, useEffect } from "react";
import { transport } from "../bridge";
import type { Model } from "../bridge/generated/Model";
import type { ReportTheme } from "../bridge/generated/ReportTheme";
import { APP_THEMES, OMARCHY, SYSTEM, SYSTEM_DARK, SYSTEM_LIGHT, appTheme, reportThemeOf, type AppTheme } from "../design/appThemes";
import { mix } from "../design/color";
import { useT } from "../i18n";
import { Button } from "../kit/Button";
import { Dialog } from "../kit/Dialog";
import { useApp } from "../state/app";
import { useReport } from "../state/report";
import { useThemeDraft, useThemeGallery } from "../state/themedraft";
import { useThemeEditor } from "./ThemeEditor";
import { BUILT_IN, dataColors } from "./themes";

/** The colours a miniature is drawn with. */
interface Look {
  app: string;
  panel: string;
  page: string;
  card: string;
  line: string;
  accent: string;
  charts: string[];
}

const lookOf = (t: AppTheme): Look => ({ app: t.app, panel: t.panel, page: t.page, card: t.card, line: t.line, accent: t.accent, charts: t.charts });

const hexOf = (v: unknown) => (typeof v === "string" && /^#[0-9a-f]{3,8}$/i.test(v) ? v : undefined);

/** A report theme's colours (a page with no chrome around it). */
function lookOfReport(theme: ReportTheme): Look {
  const j = theme.json as Record<string, unknown>;
  const page = hexOf(j.background) ?? "#ffffff";
  const text = hexOf(j.foreground) ?? "#252423";
  const charts = dataColors(theme);
  return { app: page, panel: page, page, card: hexOf(j.backgroundLight) ?? mix(page, text, 0.05), line: hexOf(j.backgroundNeutral) ?? mix(page, text, 0.16), accent: hexOf(j.tableAccent) ?? charts[0] ?? "#118DFF", charts: charts.length ? charts : ["#118DFF"] };
}

const BARS = [18, 26, 15, 22];

/** charted in miniature: bars, rail and a page with a card row, a column chart and a line. */
function Scene({ look, chrome }: { look: Look; chrome: boolean }) {
  const c = (i: number) => look.charts[i % look.charts.length]!;
  // The page fills the picture when there is no chrome to draw around it.
  const [px, py, pw, ph] = chrome ? [22, 14, 92, 52] : [0, 0, 120, 72];
  return (
    <>
      <rect width="120" height="72" fill={look.app} />
      {chrome && (
        <>
          <rect width="120" height="9" fill={look.panel} />
          <rect y="9" width="120" height="0.75" fill={look.line} />
          <rect y="9.75" width="15" height="62.25" fill={look.panel} />
          <rect x="15" y="9.75" width="0.75" height="62.25" fill={look.line} />
          <rect x="4" y="14" width="7.5" height="7.5" rx="2" fill={look.accent} />
          <rect x="4" y="25" width="7.5" height="7.5" rx="2" fill={look.line} />
          <rect x="4" y="36" width="7.5" height="7.5" rx="2" fill={look.line} />
        </>
      )}
      <rect x={px} y={py} width={pw} height={ph} rx={chrome ? 3 : 0} fill={look.page} stroke={chrome ? look.line : "none"} strokeWidth="0.75" />
      {[0, 1, 2].map((i) => (
        <rect key={i} x={px + 5 + i * ((pw - 10 + 3) / 3)} y={py + 5} width={(pw - 10 + 3) / 3 - 3} height="10" rx="2" fill={look.card} stroke={look.line} strokeWidth="0.5" />
      ))}
      {BARS.map((h, i) => (
        <rect key={i} x={px + 7 + i * 9} y={py + ph - 6 - h} width="6" height={h} rx="1.2" fill={c(i)} />
      ))}
      <polyline points={[0, 1, 2, 3, 4].map((i) => `${px + pw / 2 + 4 + i * ((pw / 2 - 12) / 4)},${py + ph - 10 - [6, 14, 10, 20, 24][i]!}`).join(" ")} fill="none" stroke={c(0)} strokeWidth="1.8" strokeLinecap="round" strokeLinejoin="round" />
      <polyline points={[0, 1, 2, 3, 4].map((i) => `${px + pw / 2 + 4 + i * ((pw / 2 - 12) / 4)},${py + ph - 10 - [3, 8, 6, 11, 13][i]!}`).join(" ")} fill="none" stroke={c(1)} strokeWidth="1.4" strokeLinecap="round" strokeLinejoin="round" />
    </>
  );
}

/** A theme's miniature; `second` draws the far half in another theme (light and dark). */
function Mini({ id, look, second, chrome = true }: { id: string; look: Look; second?: Look; chrome?: boolean }) {
  return (
    <svg className="theme-mini" viewBox="0 0 120 72" aria-hidden focusable="false">
      <Scene look={look} chrome={chrome} />
      {second && (
        <>
          <clipPath id={`theme-half-${id}`}>
            <polygon points="72,0 120,0 120,72 48,72" />
          </clipPath>
          <g clipPath={`url(#theme-half-${id})`}>
            <Scene look={second} chrome={chrome} />
          </g>
        </>
      )}
    </svg>
  );
}

function Card({ id, name, note, on, look, second, chrome, onPreview, onPick }: { id: string; name: string; note?: string; on: boolean; look: Look; second?: Look; chrome?: boolean; onPreview(): void; onPick(): void }) {
  return (
    <button type="button" role="radio" aria-label={name} aria-description={note} aria-checked={on} tabIndex={on ? 0 : -1} className={`theme-card ${on ? "is-on" : ""}`} data-theme-card={id} onClick={onPick} onPointerEnter={onPreview} onFocus={onPreview}>
      <Mini id={id} look={look} second={second} chrome={chrome} />
      <span className="theme-swatches" aria-hidden>
        {[...look.charts.slice(0, second ? 3 : 6), ...(second ? second.charts.slice(0, 3) : [])].map((c, i) => (
          <i key={i} style={{ background: c }} />
        ))}
      </span>
      <span className="theme-card-name">
        <span>{name}</span>
        {on && <Check size={13} aria-hidden />}
      </span>
      {note && <span className="theme-card-note">{note}</span>}
    </button>
  );
}

/** A group of cards as one radio group: one tab stop, arrow keys between the cards.
 * `onLeave` ends the preview when the pointer or the keyboard leaves the group, and not a
 * card: between two cards the theme in use would flash. */
function Group({ label, hint, onLeave, children }: { label: string; hint: string; onLeave(): void; children: ReactNode }) {
  const onKeyDown = (e: KeyboardEvent<HTMLDivElement>) => {
    const step = { ArrowRight: 1, ArrowDown: 1, ArrowLeft: -1, ArrowUp: -1 }[e.key];
    if (!step || e.altKey || e.ctrlKey || e.metaKey) return;
    const cards = [...e.currentTarget.querySelectorAll<HTMLElement>("[role=radio]")];
    const at = cards.indexOf(document.activeElement as HTMLElement);
    if (at < 0) return;
    e.preventDefault();
    // Left and right follow the reading direction.
    const rtl = (e.key === "ArrowLeft" || e.key === "ArrowRight") && getComputedStyle(e.currentTarget).direction === "rtl";
    cards[(at + (rtl ? -step : step) + cards.length) % cards.length]?.focus();
  };
  return (
    <section className="theme-group">
      <h3>{label}</h3>
      <p className="theme-group-hint">{hint}</p>
      <div className="theme-cards" role="radiogroup" aria-label={label} onKeyDown={onKeyDown} onPointerLeave={onLeave} onBlur={(e) => e.currentTarget.contains(e.relatedTarget) || onLeave()}>
        {children}
      </div>
    </section>
  );
}

export function ThemeGallery() {
  const { t } = useT();
  const open = useThemeGallery((s) => s.open);
  const setOpen = useThemeGallery((s) => s.set);
  const rpc = useApp((s) => s.rpc);
  const commit = useApp((s) => s.commit);
  const stored = useApp((s) => s.state?.appTheme ?? null);
  const model: Model | undefined = useApp((s) => s.state?.project?.model);
  const look = useApp((s) => s.look);
  const setApp = useThemeDraft((s) => s.setApp);
  const setDraft = useThemeDraft((s) => s.set);
  // The editor lives in the report view.
  const inReport = useReport((s) => s.view === "report");

  // The keyboard starts on the theme in use, whatever opened the gallery (the command
  // palette hands its focus back as it closes, so wait for that).
  useEffect(() => {
    if (!open) return;
    const timer = setTimeout(() => document.querySelector<HTMLElement>('.theme-gallery [role="radio"][aria-checked="true"]')?.focus(), 60);
    return () => clearTimeout(timer);
  }, [open]);

  // Nothing stays previewed once the gallery is gone.
  useEffect(() => {
    if (open) return;
    setApp(undefined);
    if (!useThemeEditor.getState().open) setDraft(undefined);
  }, [open, setApp, setDraft]);

  // The choice in effect without the preview: a stored theme, else the desktop's default.
  const choice = appTheme(stored)?.id ?? (look.onOmarchy && stored !== SYSTEM ? OMARCHY : SYSTEM);
  // What is chosen stays previewed until the core has stored it: the theme before would
  // flash in between. By then the pointer may be on another card, whose preview it is.
  const pickApp = async (id: string) => {
    setApp(id);
    await rpc({ type: "setAppTheme", theme: id });
    if (useThemeDraft.getState().app === id) setApp(undefined);
  };
  const own = model?.report.theme ?? null;
  const pinned = own && (own.json as { followDesktop?: unknown }).followDesktop !== true ? own : null;
  const pickReport = async (theme: ReportTheme | null) => {
    setDraft(theme);
    if (JSON.stringify(theme) !== JSON.stringify(own)) await commit("Change theme", [{ op: "setTheme", theme }]);
    if (useThemeDraft.getState().draft === theme) setDraft(undefined);
  };
  const light = appTheme(SYSTEM_LIGHT)!;
  const dark = appTheme(SYSTEM_DARK)!;
  const desk = look.desktop?.colors;
  const deskLook: Look | null = desk?.background && desk.foreground ? { app: desk.background, panel: mix(desk.background, desk.foreground, 0.05), page: desk.background, card: mix(desk.background, desk.foreground, 0.05), line: mix(desk.background, desk.foreground, 0.16), accent: desk.accent ?? desk.foreground, charts: [desk.accent, desk.blue, desk.green, desk.magenta, desk.cyan, desk.yellow].filter((c): c is string => !!c) } : null;
  // What a report with no theme draws with: the app theme now in effect.
  const following = look.theme ? lookOf(look.theme) : deskLook;
  const imported = pinned && !BUILT_IN.some((b) => b.name === pinned.name) ? pinned : null;

  return (
    <Dialog open={open} onOpenChange={setOpen} title={t("Themes")} width={640} side>
      <div className="theme-gallery">
        <Group label={t("App theme")} hint={t("For charted itself, and for every report that follows it.")} onLeave={() => setApp(undefined)}>
          <Card id="app-system" name={t("Match system")} note={t("%1 or %2", light.name, dark.name)} on={choice === SYSTEM} look={lookOf(light)} second={lookOf(dark)} onPreview={() => setApp(SYSTEM)} onPick={() => void pickApp(SYSTEM)} />
          {look.onOmarchy && deskLook && <Card id="app-omarchy" name={t("Omarchy")} note={t("Follows the desktop")} on={choice === OMARCHY} look={deskLook} onPreview={() => setApp(OMARCHY)} onPick={() => void pickApp(OMARCHY)} />}
          {APP_THEMES.map((th) => (
            <Card key={th.id} id={`app-${th.id}`} name={th.name} note={th.mode === "light" ? t("Light") : t("Dark")} on={choice === th.id} look={lookOf(th)} onPreview={() => setApp(th.id)} onPick={() => void pickApp(th.id)} />
          ))}
        </Group>
        {model && (
          <>
            <Group label={t("This report")} hint={t("Follows the app theme, or keeps a theme of its own: saved with the report and exported to Power BI.")} onLeave={() => setDraft(undefined)}>
              {following && <Card id="report-follow" name={t("Follow the app")} note={look.theme?.name ?? look.desktop?.name ?? t("Omarchy")} on={!pinned} look={following} chrome={false} onPreview={() => setDraft(null)} onPick={() => void pickReport(null)} />}
              {imported && <Card id="report-current" name={imported.name} note={t("In this report")} on look={lookOfReport(imported)} chrome={false} onPreview={() => setDraft(undefined)} onPick={() => {}} />}
              {BUILT_IN.map((th) => (
                <Card key={th.name} id={`report-${th.name}`} name={th.name} on={pinned?.name === th.name} look={lookOfReport(th)} chrome={false} onPreview={() => setDraft(th)} onPick={() => void pickReport(th)} />
              ))}
            </Group>
            <div className="theme-actions">
              <Button
                size="sm"
                icon={<FileUp size={14} />}
                onPress={async () => {
                  const path = await transport.pick({ title: t("Import a Power BI theme"), filters: [{ name: t("Power BI theme"), extensions: ["json"] }] });
                  if (path) await rpc({ type: "importTheme", path });
                }}
              >
                {t("Browse for themes…")}
              </Button>
              <Button
                size="sm"
                icon={<SlidersHorizontal size={14} />}
                isDisabled={!inReport}
                onPress={() => {
                  setOpen(false);
                  // Let the gallery close before the editor takes the preview over.
                  setTimeout(() => useThemeEditor.getState().set(true), 0);
                }}
              >
                {t("Customize current theme…")}
              </Button>
            </div>
          </>
        )}
      </div>
    </Dialog>
  );
}

/** The theme a new edit starts from when the report follows the app: the app theme's
 * colours under a name of the user's own. */
export const followedTheme = (app: AppTheme, name: string): ReportTheme => ({ name, json: { ...(reportThemeOf(app).json as object), name } });
