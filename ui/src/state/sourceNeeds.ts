// What a source needs from the user before a request can go on: agreeing to download a
// connector, or a database password. `useApp.rpc` asks here and tries the request again,
// so a refresh, a load or opening a project ends with the data rather than an error the
// user can do nothing about. The dialogs are drawn by query/SourceNeeds.tsx.
import { create } from "zustand";
import { isApiError } from "../bridge/transport";

export type Need = { kind: "consent" | "password"; about: string; refused: boolean };

interface SourceNeeds {
  need: (Need & { answer(given: boolean): void }) | null;
}

export const useSourceNeeds = create<SourceNeeds>(() => ({ need: null }));

/** What an error says is needed, if anything. */
export function needOf(e: unknown): Need | null {
  if (!isApiError(e) || !e.detail) return null;
  if (e.code === "consent") return { kind: "consent", about: e.detail, refused: false };
  if (e.code === "password" || e.code === "passwordRefused") return { kind: "password", about: e.detail, refused: e.code === "passwordRefused" };
  return null;
}

/** Asks for it; true once the user gave it, false when they cancelled. */
export function askFor(need: Need): Promise<boolean> {
  useSourceNeeds.getState().need?.answer(false);
  return new Promise((resolve) =>
    useSourceNeeds.setState({
      need: {
        ...need,
        answer: (given) => {
          useSourceNeeds.setState({ need: null });
          resolve(given);
        },
      },
    }),
  );
}
