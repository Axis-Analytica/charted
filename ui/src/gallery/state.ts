// Whether the sample gallery is open. The dialog itself is SampleGallery.tsx.
import { create } from "zustand";

interface GalleryState {
  open: boolean;
  show(): void;
  close(): void;
}

export const useGallery = create<GalleryState>((set) => ({
  open: false,
  show: () => set({ open: true }),
  close: () => set({ open: false }),
}));
