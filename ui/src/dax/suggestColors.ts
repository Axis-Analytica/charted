// The colours of the editor's list of suggestions, by Monaco's names and ours. All of them
// are given: what is left out Monaco fills in from its own themes, and its light one has a
// white chosen row on a dark blue we don't draw. appThemes.test.ts holds them to a contrast.
export const SUGGEST_COLORS = {
  "editorSuggestWidget.background": "--bg-overlay",
  "editorSuggestWidget.border": "--border-strong",
  "editorSuggestWidget.foreground": "--fg",
  "editorSuggestWidget.highlightForeground": "--accent-text",
  "editorSuggestWidget.selectedBackground": "--bg-active",
  "editorSuggestWidget.selectedForeground": "--fg-strong",
  "editorSuggestWidget.selectedIconForeground": "--fg-strong",
  "editorSuggestWidget.focusHighlightForeground": "--accent-text",
} as const;
