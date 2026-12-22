// The page a report opens on when none is chosen yet: the first, unless `?page=2` in
// the address or `VITE_CHARTED_START_PAGE` says otherwise (counted from 1). For
// development and the end-to-end tests, which build on the sample's blank second page
// and would otherwise draw, and query, its designed first page at every start.

/** The index of the page to open on. Anything that isn't a page number is the first. */
export function startPage(search: string, env: string | undefined): number {
  const n = Number(new URLSearchParams(search).get("page") ?? env ?? 1);
  return Number.isInteger(n) && n >= 1 ? n - 1 : 0;
}

export const START_PAGE = startPage(typeof location === "undefined" ? "" : location.search, import.meta.env?.VITE_CHARTED_START_PAGE as string | undefined);
