// Whether Start from a schema is open. The dialog itself is SchemaStart.tsx.
import { create } from "zustand";

interface SchemaStartState {
  open: boolean;
  /** The gallery sample whose page goes on the tables, if one was chosen. */
  template: string | null;
  show(template?: string): void;
  close(): void;
}

export const useSchemaStart = create<SchemaStartState>((set) => ({
  open: false,
  template: null,
  show: (template) => set({ open: true, template: template ?? null }),
  close: () => set({ open: false }),
}));
