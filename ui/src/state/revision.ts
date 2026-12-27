// Which of two states from the core is newer (kept apart from app.ts so tests can load it
// without a transport). The updates' status goes by the same rule.

/** Whether `next` may replace `current`: a reply and a pushed state can arrive in either
 * order, and the newer (by revision) wins. */
export function newer(current: { revision: number } | null, next: { revision: number }): boolean {
  return !current || next.revision >= current.revision;
}
