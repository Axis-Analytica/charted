// What is being written in a formula bar and isn't saved yet. It is kept here, not in the
// bar, so it is still there when the bar's view was closed, moved or changed for another.
import { create } from "zustand";

interface Unfinished {
  /** By what is written: its text, and what it was when the writing began. */
  texts: Record<string, { from: string; text: string }>;
}

export const useUnfinished = create<Unfinished>()(() => ({ texts: {} }));

export const forgetUnfinished = () => useUnfinished.setState({ texts: {} });

/** The text of `key` as last written, or `initial`. Once `from` (the saved text) changes, by
 * saving it or by an undo, what was written over the old one no longer counts. */
export function useUnfinishedText(key: string, from: string, initial = from) {
  const kept = useUnfinished((s) => s.texts[key]);
  const forget = () =>
    useUnfinished.setState((s) => {
      const { [key]: _, ...texts } = s.texts;
      return { texts };
    });
  const setText = (text: string) => (text === initial ? forget() : useUnfinished.setState((s) => ({ texts: { ...s.texts, [key]: { from, text } } })));
  return { text: kept?.from === from ? kept.text : initial, setText, forget };
}
