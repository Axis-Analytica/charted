/** Says that work is under way, `show(true)`, once some of it has taken `after` ms, and
 * `show(false)` when all of it is over. Quick work is never shown: it would only flicker. */
export function whileSlow(show: (on: boolean) => void, after: number) {
  let under = 0;
  return async <T>(work: Promise<T>): Promise<T> => {
    under++;
    const timer = setTimeout(() => show(true), after);
    try {
      return await work;
    } finally {
      clearTimeout(timer);
      if (--under === 0) show(false);
    }
  };
}
