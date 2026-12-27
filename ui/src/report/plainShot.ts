// A picture of a page for the agent (agent/PageSnapshot.tsx), told to what draws in it.
import { createContext } from "react";

export interface PlainShot {
  /** The picture's own id: its visuals ask the core anew, and take no answer kept from
   * before, which can be from other data. */
  id: string;
  /** The agent sees it only because charted made up every row, so what isn't made up stays
   * out: the user's own pictures, and choices left from when there was other data. */
  plain: boolean;
}

/** Null on the canvas, in exports and in every other place. */
export const ShotContext = createContext<PlainShot | null>(null);

/** Whether what is drawn here goes to an agent that may only see made-up rows. */
export const isPlain = (s: PlainShot | null) => !!s?.plain;
