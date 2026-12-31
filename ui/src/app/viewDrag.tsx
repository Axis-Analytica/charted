// Dragging a view from the left bar onto the page: a preview shows the side it lands on
// (viewDrop.ts), and letting go opens it there, beside the other. A press that doesn't move
// switches the view as ever, and the Layout menu does the same from the keyboard.
import { flushSync } from "react-dom";
import { create } from "zustand";
import { useT } from "../i18n";
import { type View, useReport } from "../state/report";
import { commandDef } from "./catalog";
import { followPointer } from "./followPointer";
import { setLayout } from "./layout";
import { pagesFor, placeView, type Shown, sideAt } from "./viewDrop";
import type { Box } from "../report/paneDrop";

const VIEW_OF: Record<string, View> = { "report-view": "report", "data-view": "data", "model-view": "model", "query-view": "query" };

interface Drag {
  command: string;
  x: number;
  y: number;
  /** Where it lands, and whether that changes anything. */
  drop: { left: boolean; box: Box } | null;
}

const useViewDrag = create<{ drag: Drag | null; said: { command: string; left: boolean } | null }>(() => ({ drag: null, said: null }));

const boxOf = (el: Element): Box => {
  const { left, top, right, bottom } = el.getBoundingClientRect();
  return { left, top, right, bottom };
};

/** What goes on being drawn while a move is under way (null: what is set). */
export const useHeld = create<{ held: Shown | null }>(() => ({ held: null }));

/** Shows `to`: the first view and the pages are the window's, the second the layout's. The
 * layout is changed in the core, a moment before the first view is: what is drawn waits for
 * both. In between a view that stays would be gone, and with it what is being written there. */
async function show(from: Shown, to: Shown): Promise<boolean> {
  if (to.second !== from.second) {
    useHeld.setState({ held: from });
    const ok = await setLayout((l) => ({ ...l, split: to.second ? { view: to.second, ratio: l.split?.ratio ?? 0.5 } : undefined }));
    if (!ok) {
      useHeld.setState({ held: null });
      return false;
    }
  }
  // A view that changes sides is put elsewhere in the page, which scrolls it to its start.
  const scrolled = [...document.querySelectorAll<HTMLElement>(".view-area .view-slot *")].filter((e) => e.scrollTop || e.scrollLeft).map((e) => ({ e, top: e.scrollTop, left: e.scrollLeft }));
  const s = useReport.getState();
  flushSync(() => {
    s.set({ view: to.view, ...pagesFor(from, to, { page: s.page, page2: s.page2 }) });
    useHeld.setState({ held: null });
  });
  for (const { e, top, left } of scrolled) if (e.isConnected && (e.scrollTop !== top || e.scrollLeft !== left)) e.scrollTo({ top, left, behavior: "instant" });
  return true;
}

/** Starts following the pointer from a button of the left bar. */
export function startViewDrag(e: React.PointerEvent, shown: Shown, ratio: number) {
  const button = (e.target as HTMLElement).closest<HTMLElement>("[data-view-button]");
  const rail = button?.closest<HTMLElement>(".rail");
  const command = button?.dataset.viewButton;
  if (!rail || !command || e.button !== 0) return;
  const view = VIEW_OF[command]!;
  const rtl = document.documentElement.dir === "rtl";
  let floor: Parameters<typeof sideAt>[2] | null = null;
  const landing = (m: PointerEvent) => {
    const at = floor && sideAt(m.clientX, m.clientY, floor);
    const to = at && placeView(shown, view, at.side);
    return to ? { to, left: (at.side === "first") !== rtl, box: at.box } : null;
  };
  followPointer(e, {
    start() {
      const area = document.querySelector(".view-area");
      if (area) floor = { area: boxOf(area), slots: [...area.querySelectorAll(".views > .view-slot")].map(boxOf), ratio, rtl };
    },
    move(m) {
      const at = landing(m);
      useViewDrag.setState({ drag: { command, x: m.clientX, y: m.clientY, drop: at && { left: at.left, box: at.box } } });
    },
    end: () => useViewDrag.setState({ drag: null }),
    drop(m) {
      const at = landing(m);
      // Let go on the bar: a click by a hand that isn't quite still.
      if (!at) return !rail.contains(document.elementFromPoint(m.clientX, m.clientY));
      void show(shown, at.to).then((ok) => ok && useViewDrag.setState({ said: { command, left: at.left } }));
    },
  });
}

/** Where the dragged view will land, its name at the pointer, and the move said aloud. */
export function ViewDragLayer() {
  const { t } = useT();
  const { drag, said } = useViewDrag();
  const name = (command: string) => t(commandDef(command)!.short!);
  return (
    <>
      <span className="visually-hidden" role="status">
        {said && (said.left ? t("%1 is now on the left", name(said.command)) : t("%1 is now on the right", name(said.command)))}
      </span>
      {drag?.drop && <div className="pane-drop" style={{ left: drag.drop.box.left, top: drag.drop.box.top, width: drag.drop.box.right - drag.drop.box.left, height: drag.drop.box.bottom - drag.drop.box.top }} aria-hidden />}
      {drag && (
        <div className="pane-drag-chip" style={{ left: Math.min(drag.x + 14, window.innerWidth - 200), top: Math.min(drag.y + 14, window.innerHeight - 60) }} aria-hidden>
          <b>{name(drag.command)}</b>
          <span>{!drag.drop ? t("Stays here") : drag.drop.left ? t("Open on the left") : t("Open on the right")}</span>
        </div>
      )}
    </>
  );
}
