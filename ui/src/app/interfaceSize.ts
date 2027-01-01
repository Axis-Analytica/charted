// How large charted draws itself. ⌘+, ⌘− and ⌘0 are for what the keyboard is on: the
// report page and the model diagram have a zoom of their own; anywhere else (a pane, a
// list, the data grid, a dialog) the keys are for the whole interface. The size is kept per
// user by the core; the desktop shell draws at it (`transport.drawInterface`).
import { useEffect } from "react";
import { transport } from "../bridge";
import { t, useLanguage } from "../i18n";
import { usePrint } from "../report/PrintLayout";
import { useApp } from "../state/app";
import { toast, useToasts } from "../state/toasts";
import { activeView } from "./layout";

/** The sizes there are, in percent: `SIZES` in crates/core/src/interfacesize.rs, which
 * takes the nearest of its own. */
export const SIZES = [80, 90, 100, 110, 125, 150, 175, 200];
export const USUAL = 100;

/** The size after `now`, larger (1) or smaller (-1); the same at the end. */
export const nextSize = (now: number, dir: 1 | -1) => (dir > 0 ? SIZES.find((s) => s > now) : [...SIZES].reverse().find((s) => s < now)) ?? now;

/** What the zoom keys are for now. */
export function zoomTarget(at: Element | null = document.activeElement): "page" | "model" | "interface" {
  const view = () => {
    if (!useApp.getState().state?.project) return "interface";
    const open = activeView();
    return open === "report" ? "page" : open === "model" ? "model" : "interface";
  };
  if (!at || at === document.body || at === document.documentElement) return view();
  // Also a dialog opened from the page, or over the diagram.
  if (at.closest('[role="dialog"], [role="alertdialog"]')) return "interface";
  if (at.closest(".model-canvas")) return "model";
  // What surrounds the view acts on it: after "Zoom out" on the toolbar, ⌘− goes on.
  if (at.closest(".topbar, .toolbar, .rail, .statusbar")) return view();
  return at.closest(".report-center") ? "page" : "interface";
}

export const sizeNow = () => useApp.getState().state?.interfaceSize ?? USUAL;

/** The size asked for last, until the core has answered: quick presses each go a step on. */
let asked: number | null = null;
let said: number | null = null;

export const sizeWords = (percent: number) => new Intl.NumberFormat(useLanguage.getState().locale, { style: "percent", maximumFractionDigits: 0 }).format(percent / 100);

/** Says the size, in the place of the one said before. */
function say(percent: number) {
  if (said !== null) useToasts.getState().dismiss(said);
  said = toast({ kind: "info", title: t("Interface %1", sizeWords(percent)) });
}

/** Sizes the interface. At the largest or the smallest the key still says so. */
export async function sizeInterface(to: (now: number) => number) {
  const now = asked ?? sizeNow();
  const size = to(now);
  // One that is still on its way is said when it is there.
  if (size === now) return asked === null ? say(size) : undefined;
  asked = size;
  const ok = await useApp.getState().rpc({ type: "setInterfaceSize", percent: size });
  // A later press has asked for another one, and says that.
  if (asked !== size) return;
  asked = null;
  if (ok) say(size);
}

/** Draws at the size that is set. A PDF is made at the usual one, whatever it is. */
export function useInterfaceSize() {
  const size = useApp((s) => s.state?.interfaceSize);
  const printing = usePrint((s) => s.job !== null);
  useEffect(() => {
    if (size !== undefined) transport.drawInterface?.(printing ? USUAL : size).catch(console.error);
  }, [size, printing]);
}
