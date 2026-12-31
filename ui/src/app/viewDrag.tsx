// Dragging a view from the left bar onto the page: a preview shows the side it lands on
// (viewDrop.ts), and letting go opens it there, beside the other. A press that doesn't move
// switches the view as ever, and the Layout menu does the same from the keyboard.
import { flushSync } from "react-dom";
import { create } from "zustand";
import { useT } from "../i18n";
import { useApp } from "../state/app";
import { type View, useReport } from "../state/report";
import { commandDef } from "./catalog";
import { followPointer } from "./followPointer";
import { activeLayout, layoutSettled, setLayout } from "./layout";
import { pagesFor, placeView, type Shown, shownWith, type Side, sideAt } from "./viewDrop";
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

const splitNow = () => activeLayout(useApp.getState().state?.workspace).split;
const shownNow = (): Shown => useHeld.getState().held ?? shownWith(useReport.getState().view, splitNow());

/** Starts following the pointer from a button of the left bar. */
export function startViewDrag(e: React.PointerEvent) {
  const button = (e.target as HTMLElement).closest<HTMLElement>("[data-view-button]");
  const rail = button?.closest<HTMLElement>(".rail");
  const command = button?.dataset.viewButton;
  if (!rail || !command || e.button !== 0) return;
  const view = VIEW_OF[command]!;
  const rtl = document.documentElement.dir === "rtl";
  // Of what is shown now, not at the press: a view can close or open meanwhile.
  const landing = (m: PointerEvent) => {
    const area = document.querySelector(".view-area");
    const at = area && sideAt(m.clientX, m.clientY, { area: boxOf(area), slots: [...area.querySelectorAll(".views > .view-slot")].map(boxOf), ratio: splitNow()?.ratio ?? 0.5, rtl });
    return at && placeView(shownNow(), view, at.side) ? { side: at.side, left: (at.side === "first") !== rtl, box: at.box } : null;
  };
  const land = async (side: Side, left: boolean) => {
    // A view that is closing still stands there: this one goes beside what stays, and not in
    // the place of it, which would lose what is being written there.
    await layoutSettled();
    const from = shownNow();
    const to = placeView(from, view, side);
    if (to && (await show(from, to))) useViewDrag.setState({ said: { command, left } });
  };
  followPointer(e, {
    move(m) {
      const at = landing(m);
      useViewDrag.setState({ drag: { command, x: m.clientX, y: m.clientY, drop: at && { left: at.left, box: at.box } } });
    },
    end: () => useViewDrag.setState({ drag: null }),
    drop(m) {
      const at = landing(m);
      // Let go on the bar: a click by a hand that isn't quite still.
      if (!at) return !rail.contains(document.elementFromPoint(m.clientX, m.clientY));
      void land(at.side, at.left);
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
