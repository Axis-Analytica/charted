// Whether Start from a schema is open. The dialog itself is SchemaStart.tsx.
import { create } from "zustand";

interface SchemaStartState {
  open: boolean;
  /** The gallery sample whose page goes on the tables, if one was chosen. */
  template: string | null;
  /** It is a ready-made model of Start from an idea, which Back goes back to. */
  idea: boolean;
  show(template?: string, idea?: boolean): void;
  close(): void;
}

export const useSchemaStart = create<SchemaStartState>((set) => ({
  open: false,
  template: null,
  idea: false,
  show: (template, idea) => set({ open: true, template: template ?? null, idea: !!idea }),
  close: () => set({ open: false }),
}));
