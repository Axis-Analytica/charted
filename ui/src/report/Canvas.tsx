// The report page: visuals at absolute positions in page units, scaled to fit. Moveable
// drags and resizes (snapping to an 8px grid and to other visuals' edges and centres);
// Selecto draws the marquee. Positions are committed once, when a gesture ends.
import { useGetData } from "../query/getDataState";
import { useCallback, useContext, useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import Moveable from "react-moveable";
import Selecto from "react-selecto";
import type { Change } from "../bridge/generated/Change";
import type { FieldRef } from "../bridge/generated/FieldRef";
import type { Model } from "../bridge/generated/Model";
import type { Page } from "../bridge/generated/Page";
import type { Position } from "../bridge/generated/Position";
import type { Visual } from "../bridge/generated/Visual";
import { Database } from "lucide-react";
import { Button } from "../kit/Button";
import { isTyping } from "../app/shortcuts";
import { useT } from "../i18n";
import { useApp } from "../state/app";
import { canvasPointer, dropFields, newVisual, updateVisual, useReport, withFields } from "../state/report";
import { useSelection } from "../state/selection";
import { isActionVisual } from "./actions";
import { paint, usePainter } from "./painter";
import { withSync } from "./sync";
import { PageBackground, wallpaperStyle } from "./backdrop";
import { useCanvasZoom } from "./canvasZoom";
import { useReportMenu } from "./ReportMenu";
import { CanvasScale, LayoutScale, layoutScale, ThemeKey } from "./scale";
import { ReportSlot } from "./slot";
import { useSteadyClicks } from "./steady";
import { effectiveTheme, themeStyle, themeTokens } from "./themes";
import { setStyleDefaults, styleDefaults, textTokens } from "./themeStyles";
import { useThemeDraft } from "../state/themedraft";
import type { ReportTheme } from "../bridge/generated/ReportTheme";
import { VisualContainer } from "./VisualContainer";

export const FIELD_MIME = "application/x-charted-field";
export const VISUAL_MIME = "application/x-charted-visual";


const GRID = 8;
const MAC = /Mac/.test(navigator.platform);

/** The report theme shown: the one being edited in the theme editor or pointed at in
 * the gallery, else the report's own; with neither, the app theme's (null: the report
 * follows the Omarchy desktop, whose tokens the whole app has). */
export function useReportTheme(model: Model): ReportTheme | null {
  const draft = useThemeDraft((s) => s.draft);
  const app = useApp((s) => s.look.theme);
  return useMemo(() => effectiveTheme(draft !== undefined ? draft : model.report.theme, app), [draft, model.report.theme, app]);
}

/** The report theme's tokens for page content, or null to follow the desktop. Also
 * makes its visual styles the format defaults that `prop` reads. */
export function usePageTheme(model: Model) {
  const desktop = useApp((s) => s.env?.desktop);
  const theme = useReportTheme(model);
  const tokens = useMemo(() => (desktop ? themeTokens(theme, desktop) : null), [theme, desktop]);
  const defaults = useMemo(() => styleDefaults(theme?.json), [theme]);
  setStyleDefaults(defaults);
  const key = useMemo(() => JSON.stringify([tokens, defaults]), [tokens, defaults]);
  // Without colours of its own, the theme's fonts still apply.
  const style = useMemo(() => (tokens ? themeStyle(tokens) : textTokens(theme?.json)), [tokens, theme]);
  return { tokens, key, style };
}

export function Canvas({ model, page, signature }: { model: Model; page: Page; signature: string }) {
  const { t } = useT();
  const commit = useApp((s) => s.commit);
  const selected = useReport((s) => s.selected);
  const select = useReport((s) => s.select);
  const scroller = useRef<HTMLDivElement>(null);
  const pageEl = useRef<HTMLDivElement>(null);
  const roomEl = useRef<HTMLDivElement>(null);
  const slot = useContext(ReportSlot);
  useSteadyClicks(scroller);
  const { scale, chartScale, room, fits } = useCanvasZoom(scroller, pageEl, page, slot);
  // The page is laid out `laid` times as large, and a transform does the rest: nothing at
  // rest, and the steps of a pinch or the wheel while they last.
  const laid = layoutScale(chartScale);
  const painting = usePainter((s) => s.armed);
  const reading = useReport((s) => s.reading);
  const [els, setEls] = useState<Map<string, HTMLElement>>(new Map());
  const moveable = useRef<Moveable>(null);
  // Where visuals are while dragging/resizing, by visual id (page units).
  const live = useRef(new Map<string, Position>());

  const register = useCallback((id: string, el: HTMLElement | null) => {
    setEls((m) => {
      if (el ? m.get(id) === el : !m.has(id)) return m;
      const n = new Map(m);
      if (el) n.set(id, el);
      else n.delete(id);
      return n;
    });
  }, []);

  const byId = useMemo(() => new Map(page.visuals.map((v) => [v.id, v])), [page.visuals]);
  // The report theme's tokens on the page (none: the page follows the desktop theme).
  const { tokens, key: themeKey, style: pageStyle } = usePageTheme(model);
  const wallpaper = useMemo(() => wallpaperStyle(page.wallpaper), [page.wallpaper]);
  const targets = selected.map((id) => els.get(id)).filter((e): e is HTMLElement => !!e);
  const guidelines = page.visuals.filter((v) => !selected.includes(v.id)).map((v) => els.get(v.id)).filter((e): e is HTMLElement => !!e);

  /** Page coordinates of a pointer event. */
  const toPage = (clientX: number, clientY: number) => {
    const r = pageEl.current!.getBoundingClientRect();
    return { x: (clientX - r.left) / scale, y: (clientY - r.top) / scale };
  };

  const commitPositions = (label: string) => {
    const changes: Change[] = [];
    for (const [id, pos] of live.current) {
      const v = byId.get(id);
      if (!v) continue;
      const width = Math.round(Math.min(pos.width, page.width));
      const height = Math.round(Math.min(pos.height, page.height));
      // Keep visuals on the page.
      const x = Math.round(Math.max(0, Math.min(page.width - width, pos.x)));
      const y = Math.round(Math.max(0, Math.min(page.height - height, pos.y)));
      const position = { ...v.position, x, y, width, height };
      if (JSON.stringify(position) !== JSON.stringify(v.position)) changes.push(updateVisual(page.id, { ...v, position }));
    }
    live.current.clear();
    if (changes.length) commit(label, changes);
  };

  const start = (id: string) => {
    const v = byId.get(id);
    if (v) live.current.set(id, { ...v.position });
  };

  const onDropField = async (fields: FieldRef[], at: { x: number; y: number }, target?: Visual) => {
    const field = fields[0];
    if (!field) return;
    if (target) {
      const next = withFields(model, target, fields);
      if (next) await commit("Add field", withSync(model, [updateVisual(page.id, next)]));
      select([target.id]);
      return;
    }
    const v = newVisual(page, field.kind === "measure" && fields.length === 1 ? "card" : "table", at);
    const filled = withFields(model, v, fields) ?? v;
    if (await commit("Add visual", [{ op: "addVisual", page: page.id, visual: filled, index: null }])) select([v.id]);
  };

  // Positions change through the model (commits, undo); move the handles with them.
  useLayoutEffect(() => {
    moveable.current?.updateRect();
  }, [page.visuals, scale, laid, selected]);

  // Keep the selection valid when visuals go away (undo, delete).
  useEffect(() => {
    const valid = selected.filter((id) => byId.has(id));
    if (valid.length !== selected.length) select(valid);
  }, [byId, selected, select]);

  return (
    <CanvasScale.Provider value={chartScale}>
      <LayoutScale.Provider value={laid}>
      <ThemeKey.Provider value={themeKey}>
      <div
        ref={scroller}
        className={`canvas-scroller ${painting ? "is-painting" : ""} ${wallpaper ? "has-wallpaper" : ""}`}
        data-zoom={fits ? "fit" : "set"}
        style={wallpaper}
        tabIndex={-1}
        onPointerDown={(e) => {
          // The keyboard follows a click: left on a page's tab, Delete would delete the page.
          if (!document.activeElement?.closest(".canvas-scroller")) e.currentTarget.focus({ preventScroll: true });
          // The room around the page counts as the canvas too.
          if (e.target === e.currentTarget || e.target === roomEl.current) {
            select([]);
            useSelection.getState().clear();
          }
        }}
        onContextMenu={(e) => {
          if (isTyping(e.target)) return;
          e.preventDefault();
          // The frame around the selected visuals covers them: it is their menu.
          const framed = (e.target as HTMLElement).closest(".moveable-control-box") && selected[0];
          useReportMenu.getState().show({ x: e.clientX, y: e.clientY, slot, ...(framed ? { kind: "visual", visual: framed } : { kind: "canvas" }) });
        }}
      >
        <div ref={roomEl} className="canvas-room" style={{ width: page.width * scale + 2 * room.x, height: page.height * scale + 2 * room.y }}>
        <div className="page-frame" style={{ width: page.width * scale, height: page.height * scale }}>
          <div
            ref={pageEl}
            className="page"
            data-testid="report-page"
            aria-label={t("Page %1", page.name)}
            data-themed={tokens ? "" : undefined}
            data-laid={laid === 1 ? undefined : ""}
            style={{ ...pageStyle, width: page.width * laid, height: page.height * laid, transform: laid === scale && laid !== 1 ? undefined : `scale(${scale / laid})`, "--laid": laid, "--unzoom": Math.max(0.25, Math.min(2, 1 / scale)) } as React.CSSProperties}
            onPointerMove={(e) => (canvasPointer.at = toPage(e.clientX, e.clientY))}
            onPointerDown={(e) => {
              if (e.target === e.currentTarget && !e.shiftKey && !e.ctrlKey && !e.metaKey) {
                select([]);
                useSelection.getState().clear();
              }
            }}
            onDragOver={(e) => {
              if (e.dataTransfer.types.includes(FIELD_MIME) || e.dataTransfer.types.includes(VISUAL_MIME)) {
                e.preventDefault();
                e.dataTransfer.dropEffect = "copy";
              }
            }}
            onDrop={(e) => {
              const at = toPage(e.clientX, e.clientY);
              const field = e.dataTransfer.getData(FIELD_MIME);
              const type = e.dataTransfer.getData(VISUAL_MIME);
              const hit = (e.target as HTMLElement).closest<HTMLElement>("[data-visual]");
              const target = hit ? byId.get(hit.dataset.visual!) : undefined;
              if (field) {
                e.preventDefault();
                onDropField(dropFields(field), at, target);
              } else if (type) {
                e.preventDefault();
                const v = newVisual(page, type, at);
                commit("Add visual", [{ op: "addVisual", page: page.id, visual: v, index: null }]).then((ok) => ok && select([v.id]));
              }
            }}
          >
            <PageBackground page={page} />
            {page.visuals.filter((v) => !v.hidden).map((v) => (
              <VisualContainer
                key={v.id}
                visual={v}
                page={page}
                model={model}
                signature={signature}
                selected={!reading && selected.includes(v.id)}
                register={register}
                onPointerDown={(e) => {
                  // Reading view selects nothing; Ctrl+click on a button uses it.
                  if (reading || ((e.ctrlKey || e.metaKey) && isActionVisual(v.visualType))) return;
                  // The right button (or Ctrl+click on a Mac) opens the menu, which selects.
                  if (e.button !== 0 || (e.ctrlKey && MAC)) return;
                  // Canvas shortcuts (Delete, copy, paste) follow a click from a pane.
                  if (!document.activeElement?.closest(".canvas-scroller")) (e.currentTarget as HTMLElement).focus({ preventScroll: true });
                  // The format painter gives the clicked visual the copied look.
                  if (usePainter.getState().armed) {
                    void paint(page.id, [v.id]);
                    select([v.id]);
                    return;
                  }
                  if (e.shiftKey || e.ctrlKey || e.metaKey) {
                    select(selected.includes(v.id) ? selected.filter((x) => x !== v.id) : [...selected, v.id]);
                  } else if (!selected.includes(v.id)) select([v.id]);
                }}
              />
            ))}
            {page.visuals.length === 0 &&
              (model.tables.length === 0 ? (
                // A new project: data comes first.
                <div className="page-empty has-action">
                  <p>{t("This project has no data yet")}</p>
                  <p className="page-empty-hint">{t("Get data from a CSV, Excel, Parquet or JSON file, a folder of files, or a database.")}</p>
                  <Button variant="primary" icon={<Database size={15} />} onPress={() => useGetData.getState().show()}>
                    {t("Get data")}
                  </Button>
                </div>
              ) : (
                <div className="page-empty">
                  <p>{t("Build visuals with your data")}</p>
                  <p className="page-empty-hint">{t("Select or drag fields from the Fields pane onto the report canvas.")}</p>
                </div>
              ))}
            <Moveable
              ref={moveable}
              target={reading ? [] : targets}
              draggable
              resizable={targets.length === 1}
              origin={false}
              keepRatio={false}
              throttleDrag={0}
              throttleResize={0}
              snappable
              snapGridWidth={GRID * laid}
              snapGridHeight={GRID * laid}
              snapThreshold={6 * laid}
              isDisplaySnapDigit={false}
              snapDirections={{ left: true, top: true, right: true, bottom: true, center: true, middle: true }}
              elementSnapDirections={{ left: true, top: true, right: true, bottom: true, center: true, middle: true }}
              elementGuidelines={guidelines}
              renderDirections={["nw", "n", "ne", "w", "e", "sw", "s", "se"]}
              className="moveable-control"
              zoom={laid / scale}
              onDragStart={(e) => start(e.target.getAttribute("data-visual")!)}
              onDrag={(e) => {
                const id = e.target.getAttribute("data-visual")!;
                const v = byId.get(id);
                if (!v) return;
                const [dx = 0, dy = 0] = e.beforeTranslate;
                e.target.style.transform = `translate(${dx}px, ${dy}px)`;
                live.current.set(id, { ...v.position, x: v.position.x + dx / laid, y: v.position.y + dy / laid });
              }}
              onDragEnd={(e) => {
                e.target.style.transform = "";
                commitPositions("Move visual");
              }}
              onDragGroupStart={(e) => e.events.forEach((ev) => start(ev.target.getAttribute("data-visual")!))}
              onDragGroup={(e) =>
                e.events.forEach((ev) => {
                  const id = ev.target.getAttribute("data-visual")!;
                  const v = byId.get(id);
                  if (!v) return;
                  const [dx = 0, dy = 0] = ev.beforeTranslate;
                  ev.target.style.transform = `translate(${dx}px, ${dy}px)`;
                  live.current.set(id, { ...v.position, x: v.position.x + dx / laid, y: v.position.y + dy / laid });
                })
              }
              onDragGroupEnd={(e) => {
                e.targets.forEach((el) => ((el as HTMLElement).style.transform = ""));
                commitPositions("Move visuals");
              }}
              onResizeStart={(e) => {
                start(e.target.getAttribute("data-visual")!);
                e.setMin([64 * laid, 48 * laid]);
              }}
              onResize={(e) => {
                const id = e.target.getAttribute("data-visual")!;
                const v = byId.get(id);
                if (!v) return;
                e.target.style.width = `${e.width}px`;
                e.target.style.height = `${e.height}px`;
                const [dx = 0, dy = 0] = e.drag.beforeTranslate;
                e.target.style.transform = `translate(${dx}px, ${dy}px)`;
                live.current.set(id, { ...v.position, x: v.position.x + dx / laid, y: v.position.y + dy / laid, width: e.width / laid, height: e.height / laid });
              }}
              onResizeEnd={(e) => {
                e.target.style.transform = "";
                commitPositions("Resize visual");
              }}
            />
          </div>
          <Selecto
            container={scroller.current}
            dragContainer={scroller.current}
            selectableTargets={reading ? [] : [".visual"]}
            hitRate={0}
            selectByClick={false}
            selectFromInside={false}
            toggleContinueSelect={["shift"]}
            ratio={0}
            dragCondition={(e) => {
              const t = e.inputEvent.target as HTMLElement;
              return !t.closest(".visual") && !t.closest(".moveable-control");
            }}
            onSelectEnd={(e) => {
              const ids = e.selected.map((el) => el.getAttribute("data-visual")!).filter(Boolean);
              // Shift, Ctrl or Cmd adds to the selection, as when clicking visuals.
              const { shiftKey, ctrlKey, metaKey } = e.inputEvent;
              select(shiftKey || ctrlKey || metaKey ? [...new Set([...selected, ...ids])] : ids);
            }}
          />
        </div>
        </div>
      </div>
      </ThemeKey.Provider>
      </LayoutScale.Provider>
    </CanvasScale.Provider>
  );
}
