/** Where among `others` (their middles, in reading order) something dropped at `x` goes. */
export function dropIndex(x: number, others: number[], rtl: boolean): number {
  return others.filter((m) => (rtl ? m > x : m < x)).length;
}
