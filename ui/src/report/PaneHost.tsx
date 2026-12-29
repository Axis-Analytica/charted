// A spot for report panes: at a side or along the bottom (with a resizable edge), or
// floating over the report (resized from its corner). Panes that share it are tabs. A pane
// is dragged by its header or tab (paneDrag.tsx), or moved from the menu on its grip, which
// right-clicking the header opens too. Where panes are is in the user's layout
// (app/layout.ts, crates/core/src/workspace.rs).
import { GripVertical, X } from "lucide-react";
import { type CSSProperties, type ReactNode, useRef, useState } from "react";
import type { Layout } from "../bridge/generated/Layout";
import type { Near } from "../bridge/generated/Near";
import type { Place } from "../bridge/generated/Place";
import { frontOf, movePane, type PaneId, paneOf, setLayout, showPane, spotsAt, useColumn, withoutPanes, withPanes } from "../app/layout";
import { COLUMN_WIDTH, spotWidth } from "../app/layoutModel";
import { useT } from "../i18n";
import { IconButton } from "../kit/Button";
import { ContextMenu, type ContextMenuItem, type ContextMenuState } from "../kit/ContextMenu";
import { useRoving } from "../kit/roving";
import { BOTTOM_HEIGHT, DEFAULT_FLOAT, onScreenSide, PANE_LABELS, sayMoved, startPaneDrag, usePaneDrag } from "./paneDrag";

const PLACES: Place[] = ["left", "right", "bottom", "float"];
/** What the page keeps, whatever the panes around it want. */
const KEEP = { width: 240, height: 160 };

const rtl = () => document.documentElement.dir === "rtl";

/** Follows the pointer from `e`, calling `step` with how far it moved, then `done`. */
function track(e: React.PointerEvent, step: (dx: number, dy: number) => void, done: () => void) {
  e.preventDefault();
  e.stopPropagation();
  const [sx, sy] = [e.clientX, e.clientY];
  let moved = false;
  const move = (m: PointerEvent) => {
    moved = true;
    step(m.clientX - sx, m.clientY - sy);
  };
  const up = () => {
    window.removeEventListener("pointermove", move);
    window.removeEventListener("pointerup", up);
    window.removeEventListener("pointercancel", up);
    if (moved) done();
  };
  window.addEventListener("pointermove", move);
  window.addEventListener("pointerup", up);
  window.addEventListener("pointercancel", up);
}

export interface PaneSpotProps {
  panes: PaneId[];
  front: PaneId;
  place: Place;
  layout: Layout;
  /** A narrow window's one column of panes. */
  column?: boolean;
  /** The one pane beside a view that isn't a report: there is nothing to share a place with. */
  alone?: boolean;
  /** Whether it is the first spot of its place. */
  first: boolean;
  render(pane: PaneId): ReactNode;
}

export function PaneSpot({ panes, front, place, layout, column, alone, first, render }: PaneSpotProps) {
  const { t } = useT();
  const ref = useRef<HTMLDivElement>(null);
  const tabs = useRef<HTMLDivElement>(null);
  const roving = useRoving(tabs);
  const hover = useRef<ReturnType<typeof setTimeout>>(undefined);
  const unhover = () => {
    clearTimeout(hover.current);
    hover.current = undefined;
  };
  const [menu, setMenu] = useState<ContextMenuState | null>(null);
  const dragged = usePaneDrag((s) => (s.drag && panes.includes(s.drag.pane) ? s.drag.pane : null));
  const float = place === "float";
  const at = paneOf(layout, front);
  const label = (p: PaneId) => t(PANE_LABELS[p]);

  /** Moves a pane from the menu: said aloud, and the keyboard stays with the pane. */
  const move = async (pane: PaneId, to: Place, near?: Near, said?: string) => {
    useColumn.setState({ tab: pane });
    if (!(await movePane(pane, to, { near }))) return;
    if (said) usePaneDrag.setState({ said });
    else sayMoved(t, pane, to, near?.how === "tabs" ? (near.pane as PaneId) : undefined);
    requestAnimationFrame(() => document.querySelector<HTMLElement>(`.pane-host[data-pane="${pane}"] .pane-grip`)?.focus());
  };

  const openMenu = (pane: PaneId, x: number, y: number) => {
    const where = paneOf(layout, pane).place;
    // One step along the row: out of a shared spot, or past the next one. Left and right
    // are as on screen; the layout's order follows the reading direction.
    const row = spotsAt(layout, where);
    const i = row.findIndex((s) => s.includes(pane));
    const others = row[i]!.filter((p) => p !== pane);
    const step = (by: -1 | 1): Near | null => {
      const beside = others[0] ?? row[i + by]?.[0];
      return beside && !float ? { pane: beside, how: by < 0 ? "before" : "after" } : null;
    };
    const [toLeft, toRight] = rtl() ? [step(1), step(-1)] : [step(-1), step(1)];
    const all = PLACES.flatMap((p) => spotsAt(layout, p)).filter((s) => !s.includes(pane));
    const dock: Record<string, string> = { left: t("Dock on the left"), right: t("Dock on the right"), bottom: t("Dock along the bottom"), float: t("Float") };
    const places: ContextMenuItem[] = (rtl() ? (["right", "left", "bottom", "float"] as const) : PLACES).map((p) => ({
      id: p,
      label: dock[onScreenSide(p)]!,
      disabled: where === p && !others.length && (row.length === 1 || p === "float"),
      run: () => void move(pane, p),
    }));
    setMenu({
      x,
      y,
      label: t("Move %1", label(pane)),
      items: [
        ...places,
        ...(alone
          ? []
          : [
              null,
              { id: "move-left", label: t("Move left"), disabled: !toLeft, run: () => void move(pane, where, toLeft!, t("%1 moved left", label(pane))) },
              { id: "move-right", label: t("Move right"), disabled: !toRight, run: () => void move(pane, where, toRight!, t("%1 moved right", label(pane))) },
            ]),
        null,
        ...(all.length && !alone ? [{ label: t("Share a place, as tabs"), items: all.map((s) => frontOf(layout, s)).map((p) => ({ id: `tabs-${p}`, label: t("With %1", label(p)), run: () => void move(pane, "right", { pane: p, how: "tabs" }) })) }, null] : []),
        { id: "hide", label: t("Hide pane"), run: () => void movePane(pane, "hidden").then(() => sayMoved(t, pane, "hidden")) },
        ...(alone ? [] : [{ id: "reset", label: t("Reset pane layout"), run: () => void setLayout(withoutPanes) }]),
      ],
    });
  };
  /** The pane a press on the header is about: the tab's, or the one in front. */
  const paneAt = (target: EventTarget) => ((target as HTMLElement).closest<HTMLElement>("[data-tab]")?.dataset.tab as PaneId | undefined) ?? front;
  const onHead = (target: EventTarget) => !!(target as HTMLElement).closest(".pane-head, .pane-switch, .pane-grip");

  const startResize = (e: React.PointerEvent) => {
    const el = ref.current!;
    const box = el.getBoundingClientRect();
    if (float) {
      const start = { ...DEFAULT_FLOAT, ...at.float, width: box.width, height: box.height };
      let next = start;
      return track(
        e,
        (dx, dy) => {
          next = { ...start, width: Math.max(180, start.width + dx), height: Math.max(120, start.height + dy) };
          Object.assign(el.style, { width: `${next.width}px`, height: `${next.height}px` });
        },
        () => void setLayout((l) => withPanes(l, panes, { float: next })),
      );
    }
    const mirrored = rtl();
    if (place === "bottom") {
      // The edge between two panes along the bottom: what one gains the other gives.
      const before = el.previousElementSibling as HTMLElement;
      const row = [...el.parentElement!.querySelectorAll<HTMLElement>(":scope > .pane-host")];
      const widths = row.map((s) => s.getBoundingClientRect().width);
      const mean = widths.reduce((a, b) => a + b, 0) / row.length;
      const i = row.indexOf(el);
      const pair = widths[i - 1]! + widths[i]!;
      const from = widths[i]!;
      return track(
        e,
        (dx) => {
          widths[i] = Math.max(160, Math.min(pair - 160, from + (mirrored ? dx : -dx)));
          widths[i - 1] = pair - widths[i]!;
          before.style.flexGrow = String(widths[i - 1]! / mean);
          el.style.flexGrow = String(widths[i]! / mean);
        },
        () => void setLayout((l) => row.reduce((next, s, n) => withPanes(next, s.dataset.panes!.split(" "), { share: widths[n]! / mean }), l)),
      );
    }
    // A pane at the right grows as its edge moves left (mirrored right to left).
    const sign = (place === "right") !== mirrored ? -1 : 1;
    const room = (el.parentElement!.querySelector(".report-middle")?.getBoundingClientRect().width ?? 0) - KEEP.width;
    let w = box.width;
    track(
      e,
      (dx) => {
        w = Math.max(180, Math.min(640, box.width + Math.max(0, room), box.width + sign * dx));
        el.style.setProperty("--pane-w", `${w}px`);
      },
      () => void setLayout((l) => withPanes(l, panes, { width: w })),
    );
  };

  const f = at.float ?? DEFAULT_FLOAT;
  const style: CSSProperties = float
    ? // Within the window, however small it is now.
      { left: `min(${f.x}px, 100% - 80px)`, top: `min(${f.y}px, 100% - 34px)`, width: f.width, height: f.height }
    : place === "bottom"
      ? { flexGrow: alone ? 1 : (at.share ?? 1) }
      : ({ "--pane-w": `${column ? COLUMN_WIDTH : spotWidth(layout, panes)}px` } as CSSProperties);
  const shared = panes.length > 1;
  return (
    <div
      ref={ref}
      className={`pane-host is-${place} ${shared || column ? "has-tabs" : ""} ${column ? "is-column" : ""} ${dragged ? "is-dragged" : ""}`}
      data-pane={front}
      data-panes={[front, ...panes.filter((p) => p !== front)].join(" ")}
      data-place={place}
      data-column={column ? "" : undefined}
      style={style}
      onPointerDown={(e) => {
        const button = (e.target as HTMLElement).closest("button, input, select, [role=button]");
        if (onHead(e.target) && (!button || button.matches(".pane-grip, [data-tab]"))) startPaneDrag(e, paneAt(e.target), layout, t);
      }}
      // The web view must not start a drag of its own from a header.
      onDragStart={(e) => onHead(e.target) && e.preventDefault()}
      onContextMenu={(e) => {
        if (!onHead(e.target)) return;
        e.preventDefault();
        openMenu(paneAt(e.target), e.clientX, e.clientY);
      }}
      onKeyDown={(e) => {
        // Shift+F10 or the Menu key on the header opens the same menu.
        if ((e.key === "ContextMenu" || (e.key === "F10" && e.shiftKey)) && onHead(e.target)) {
          e.preventDefault();
          const r = (e.target as HTMLElement).getBoundingClientRect();
          openMenu(paneAt(e.target), r.left, r.bottom);
        }
      }}
    >
      <button
        type="button"
        className="pane-grip"
        aria-label={t("Move %1", label(front))}
        aria-haspopup="menu"
        title={t("Drag to move; click for more places")}
        onClick={(e) => {
          const r = e.currentTarget.getBoundingClientRect();
          openMenu(front, r.left, r.bottom);
        }}
      >
        <GripVertical size={14} />
      </button>
      {(shared || column) && (
        <div className="pane-switch" role="tablist" aria-label={t("Panes")} ref={tabs} {...roving}>
          {panes.map((p) => (
            <button
              key={p}
              type="button"
              role="tab"
              data-tab={p}
              aria-selected={p === front}
              aria-controls={`pane-${p}`}
              onClick={() => (column ? useColumn.setState({ tab: p }) : void showPane(p))}
              // A field dragged over a tab brings its pane forward, to be dropped in it.
              onDragOver={() => {
                if (p !== front) hover.current ??= setTimeout(() => (column ? useColumn.setState({ tab: p }) : void showPane(p)), 400);
              }}
              onDragLeave={unhover}
              onDrop={unhover}
            >
              {label(p)}
            </button>
          ))}
        </div>
      )}
      {panes.map((p) => (
        <div key={p} id={`pane-${p}`} className="pane-panel" role={shared || column ? "tabpanel" : undefined} aria-label={shared || column ? label(p) : undefined} hidden={p !== front}>
          {render(p)}
        </div>
      ))}
      <span className="pane-close">
        <IconButton label={t("Close %1", label(front))} icon={<X size={14} />} onPress={() => void movePane(front, "hidden")} />
      </span>
      {!column && !(place === "bottom" && first) && <div className={`pane-resize ${float ? "is-corner" : ""}`} aria-hidden onPointerDown={startResize} />}
      {menu && <ContextMenu menu={menu} onClose={() => setMenu(null)} />}
    </div>
  );
}

/** The panes along the bottom, under the page, with an edge that makes them higher. */
export function PaneBottom({ height, children }: { height?: number; children: ReactNode }) {
  const ref = useRef<HTMLDivElement>(null);
  const start = (e: React.PointerEvent) => {
    const el = ref.current!;
    const from = el.getBoundingClientRect().height;
    const most = el.parentElement!.getBoundingClientRect().height - KEEP.height;
    let h = from;
    track(
      e,
      (_dx, dy) => {
        h = Math.max(120, Math.min(most, from - dy));
        el.style.height = `${h}px`;
      },
      () => void setLayout((l) => ({ ...l, bottomHeight: h })),
    );
  };
  return (
    <div className="pane-bottom" ref={ref} style={{ height: height ?? BOTTOM_HEIGHT }}>
      <div className="pane-resize is-top" aria-hidden onPointerDown={start} />
      {children}
    </div>
  );
}
