// Whether Start from a schema is open. The dialog itself is SchemaStart.tsx.
import { create } from "zustand";

interface SchemaStartState {
  open: boolean;
  show(): void;
  close(): void;
}

export const useSchemaStart = create<SchemaStartState>((set) => ({
  open: false,
  show: () => set({ open: true }),
  close: () => set({ open: false }),
}));
