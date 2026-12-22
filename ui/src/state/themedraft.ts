// The theme being edited in the theme editor or pointed at in the theme gallery, shown
// on the canvas as a live preview (view state). `undefined` when nobody is editing;
// `null` previews following the app theme. OK commits it as one undoable step; Cancel
// drops it. `app` is the same for the app theme: a choice ("system", "omarchy" or a
// theme's id) previewed while the gallery points at it.
import { create } from "zustand";
import type { ReportTheme } from "../bridge/generated/ReportTheme";

export const useThemeDraft = create<{ draft: ReportTheme | null | undefined; app: string | undefined; set(draft: ReportTheme | null | undefined): void; setApp(app: string | undefined): void }>((set) => ({
  draft: undefined,
  app: undefined,
  set: (draft) => set({ draft }),
  setApp: (app) => set({ app }),
}));

/** Whether the theme gallery is open (the Themes button, the status bar, the palette). */
export const useThemeGallery = create<{ open: boolean; set(open: boolean): void }>((set) => ({ open: false, set: (open) => set({ open }) }));
