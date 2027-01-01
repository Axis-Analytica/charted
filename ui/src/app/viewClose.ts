import { createContext, type ReactNode } from "react";

/** The × of a second view, for the toolbar above it: it is in the row like the rest, so
 * nothing can lie under it. */
export const ViewClose = createContext<ReactNode>(null);
