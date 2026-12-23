// The DAX editors on screen, so that a menu item (Edit > Undo in the native menu bar)
// can act on the one the keyboard is in. Kept apart from DaxEditor.tsx so that asking
// doesn't load the editor.
export interface TextEditor {
  hasTextFocus(): boolean;
  trigger(source: string, handlerId: string, payload: unknown): void;
  /** The text being edited, which knows whether typing can be redone. */
  getModel?(): { canRedo(): boolean } | null;
}

export const editors = new Set<TextEditor>();

export const focusedEditor = (): TextEditor | null => [...editors].find((e) => e.hasTextFocus()) ?? null;
