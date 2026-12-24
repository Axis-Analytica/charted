// The row under the canvas: the pages, and at its end the canvas's zoom. A tab is
// dragged to another place, or moved with Alt and the arrow keys; right-clicking one, or
// the Menu key or Shift+F10 on it, opens its menu.
import { MessageSquare, Plus } from "lucide-react";
import { useContext, useEffect, useRef, useState } from "react";
import { create } from "zustand";
import type { Model } from "../bridge/generated/Model";
import type { Page } from "../bridge/generated/Page";
import { useT } from "../i18n";
import { IconButton } from "../kit/Button";
import { useApp } from "../state/app";
import { pageSettings, useReport } from "../state/report";
import { dropIndex } from "./dropIndex";
import { useReportMenu } from "./ReportMenu";
import { ReportSlot } from "./slot";
import { ZoomControl } from "./ZoomControl";

/** The tab being renamed: a command (the menus, F2) starts it. */
export const useRenaming = create<{ page: string | null; slot: 0 | 1 }>(() => ({ page: null, slot: 0 }));

export function PageTabs({ model, page, reading, addPage }: { model: Model; page: Page; reading: boolean; addPage(): void }) {
  const { t } = useT();
  const commit = useApp((s) => s.commit);
  const slot = useContext(ReportSlot);
  const setReport = useReport((s) => s.set);
  const show = (id: string) => setReport(slot ? { page2: id, selected: [], slot } : { page: id, selected: [], slot });
  const renaming = useRenaming((s) => (s.slot === slot ? s.page : null));
  const rename = (id: string | null) => useRenaming.setState({ page: id, slot });
  const pages = model.report.pages;
  const list = useRef<HTMLDivElement>(null);
  const [drag, setDrag] = useState<{ id: string; dx: number; to: number } | null>(null);
  const [said, setSaid] = useState("");
  const stop = useRef<(() => void) | null>(null);
  useEffect(() => () => stop.current?.(), []);

  const tabOf = (id: string) => list.current?.querySelector<HTMLElement>(`[data-page="${CSS.escape(id)}"] [role=tab]`);
  const move = async (p: Page, to: number) => {
    if (to < 0 || to >= pages.length || pages[to]?.id === p.id) return false;
    if (!(await commit("Move page", [{ op: "movePage", page: p.id, index: to }]))) return false;
    setSaid(t("%1 is now page %2 of %3", p.name, to + 1, pages.length));
    return true;
  };

  const startDrag = (e: React.PointerEvent, p: Page, index: number) => {
    if (reading || e.button !== 0 || (e.ctrlKey && /Mac/.test(navigator.platform)) || pages.length < 2) return;
    const row = list.current!;
    const from = { x: e.clientX, scroll: row.scrollLeft };
    const rtl = document.documentElement.dir === "rtl";
    let now: { to: number } | null = null;
    let x = e.clientX;
    let frame = 0;
    const update = () => {
      const others = [...row.querySelectorAll<HTMLElement>("[data-page]")].filter((el) => el.dataset.page !== p.id);
      const to = dropIndex(x, others.map((el) => el.getBoundingClientRect()).map((r) => r.left + r.width / 2), rtl);
      now = { to };
      setDrag({ id: p.id, dx: x - from.x + row.scrollLeft - from.scroll, to });
    };
    // Held at an end of a row that is longer than the window, it scrolls on.
    const scroll = () => {
      const r = row.getBoundingClientRect();
      const by = x < r.left + 24 ? -6 : x > r.right - 24 ? 6 : 0;
      const before = row.scrollLeft;
      if (by) row.scrollLeft += by;
      if (row.scrollLeft !== before) update();
      frame = requestAnimationFrame(scroll);
    };
    const onMove = (ev: PointerEvent) => {
      if (ev.pointerId !== e.pointerId) return;
      x = ev.clientX;
      if (!now) {
        if (Math.abs(x - from.x) < 4) return;
        frame = requestAnimationFrame(scroll);
      }
      update();
    };
    const end = () => {
      cancelAnimationFrame(frame);
      window.removeEventListener("pointermove", onMove);
      window.removeEventListener("pointerup", onUp);
      window.removeEventListener("pointercancel", end);
      window.removeEventListener("keydown", onKey, true);
      stop.current = null;
      setDrag(null);
    };
    const onUp = (ev: PointerEvent) => {
      if (ev.pointerId !== e.pointerId) return;
      const to = now?.to;
      end();
      if (to === undefined) return;
      show(p.id);
      if (to !== index) void move(p, to);
    };
    const onKey = (ev: KeyboardEvent) => {
      if (ev.key !== "Escape") return;
      ev.preventDefault();
      ev.stopPropagation();
      end();
    };
    stop.current?.();
    stop.current = end;
    window.addEventListener("pointermove", onMove);
    window.addEventListener("pointerup", onUp);
    window.addEventListener("pointercancel", end);
    window.addEventListener("keydown", onKey, true);
  };

  const openMenu = (p: Page, x: number, y: number) => {
    if (reading) return;
    // The page's commands act on the page shown.
    if (p.id !== page.id) show(p.id);
    useReportMenu.getState().show({ x, y, slot, kind: "page" });
  };

  const others = drag ? pages.filter((p) => p.id !== drag.id) : [];
  const still = drag && pages.findIndex((p) => p.id === drag.id) === drag.to;
  /** Which side of a tab the dragged one would land on. */
  const landing = (id: string) => {
    if (!drag || still) return "";
    if (others[drag.to]?.id === id) return "is-drop-before";
    return drag.to === others.length && others[others.length - 1]?.id === id ? "is-drop-after" : "";
  };

  return (
    <nav className="page-tabs" aria-label={t("Pages")}>
      <div ref={list} role="tablist" className={`page-tab-list ${drag ? "is-dragging" : ""}`}>
        {pages.map((p, i) =>
          reading && p.hidden && p.id !== page.id ? null : (
            <div
              key={p.id}
              data-page={p.id}
              className={`page-tab ${p.id === page.id ? "is-on" : ""} ${p.hidden ? "is-hidden" : ""} ${p.tooltip ? "is-tooltip" : ""} ${drag?.id === p.id ? "is-dragged" : ""} ${landing(p.id)}`}
              style={drag?.id === p.id ? { transform: `translateX(${drag.dx}px)` } : undefined}
              title={p.hidden && !reading ? t("Hidden page") : undefined}
            >
              {renaming === p.id && !reading ? (
                <input
                  className="page-tab-input"
                  autoFocus
                  defaultValue={p.name}
                  aria-label={t("Page name")}
                  onFocus={(e) => e.target.select()}
                  onBlur={(e) => {
                    // Escape has ended it already: nothing to keep.
                    if (useRenaming.getState().page !== p.id) return;
                    rename(null);
                    const name = e.target.value.trim();
                    if (name && name !== p.name) commit("Rename page", [{ op: "setPage", page: p.id, settings: { ...pageSettings(p), name } }]);
                  }}
                  onKeyDown={(e) => {
                    e.stopPropagation();
                    if (e.key === "Enter") (e.target as HTMLInputElement).blur();
                    if (e.key === "Escape") rename(null);
                  }}
                />
              ) : (
                <button
                  type="button"
                  role="tab"
                  aria-selected={p.id === page.id}
                  onClick={() => show(p.id)}
                  onDoubleClick={() => !reading && rename(p.id)}
                  onPointerDown={(e) => startDrag(e, p, i)}
                  onContextMenu={(e) => {
                    e.preventDefault();
                    openMenu(p, e.clientX, e.clientY);
                  }}
                  onKeyDown={(e) => {
                    if (reading) return;
                    if (e.key === "F2") rename(p.id);
                    if ((e.key === "Delete" || e.key === "Backspace") && pages.length > 1) commit("Delete page", [{ op: "removePage", page: p.id }]);
                    if (e.key === "ContextMenu" || (e.key === "F10" && e.shiftKey)) {
                      e.preventDefault();
                      const r = e.currentTarget.getBoundingClientRect();
                      openMenu(p, r.left, r.top);
                    }
                    if (e.altKey && (e.key === "ArrowLeft" || e.key === "ArrowRight")) {
                      e.preventDefault();
                      // The way the arrow points, also where the tabs run right to left.
                      const later = (e.key === "ArrowRight") !== (document.documentElement.dir === "rtl");
                      // Its element moves in the row, which can cost it the keyboard.
                      void move(p, i + (later ? 1 : -1)).then((ok) => ok && requestAnimationFrame(() => tabOf(p.id)?.focus()));
                    }
                  }}
                >
                  {p.name}
                  {p.tooltip && <MessageSquare size={11} className="page-tab-tip" aria-hidden />}
                </button>
              )}
            </div>
          ),
        )}
      </div>
      {!reading && <IconButton label={t("New page")} icon={<Plus size={14} />} onPress={addPage} />}
      <span className="visually-hidden" role="status">
        {said}
      </span>
      <span className="page-tabs-space" />
      <ZoomControl slot={slot} />
    </nav>
  );
}
