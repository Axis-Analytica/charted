import { create } from "zustand";

export interface Toast {
  id: number;
  kind: "info" | "success" | "error";
  title: string;
  detail?: string;
  /** Says something to act on: stays until dismissed, as an error does. */
  stay?: boolean;
  /** Something still going on, with a way to stop it: stays until dismissed in code. */
  cancel?: () => void;
}

interface ToastStore {
  toasts: Toast[];
  dismiss(id: number): void;
}

let next = 1;

export const useToasts = create<ToastStore>((set) => ({
  toasts: [],
  dismiss: (id) => set((s) => ({ toasts: s.toasts.filter((t) => t.id !== id) })),
}));

const same = (a: Omit<Toast, "id">, b: Omit<Toast, "id">) => a.kind === b.kind && a.title === b.title && a.detail === b.detail;

/** Shows a toast. Errors stay until dismissed; others fade after a few seconds. A toast
 * that says exactly what one on screen already says takes its place rather than
 * stacking under it (the same refusal twice is one message, shown anew). Returns its id,
 * for `dismiss`. */
export function toast(t: Omit<Toast, "id">): number {
  const id = next++;
  // At most four, but never at the cost of the way to stop something.
  const room = (all: Toast[]) => {
    const extra = all.filter((o) => !o.cancel).slice(0, Math.max(0, all.length - 3));
    return all.filter((o) => !extra.includes(o));
  };
  useToasts.setState((s) => ({ toasts: [...room(s.toasts.filter((o) => o.cancel || t.cancel || !same(o, t))), { ...t, id }] }));
  if (t.kind !== "error" && !t.stay && !t.cancel) setTimeout(() => useToasts.getState().dismiss(id), 3500);
  return id;
}
