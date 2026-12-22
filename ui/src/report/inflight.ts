// Which visual queries somebody is still waiting for. A visual's result is shared (and
// cached) by key, so several views can wait for one query; when the last of them goes
// away before it has answered (the user left the page, or the view), the query is
// cancelled in the core instead of running on against the queries of what is on screen
// now. Kept apart from data.ts so it can be tested without a transport.

interface Entry {
  tags: string[];
  waiting: number;
  done: boolean;
}

export interface Inflight {
  /** A query was sent: its cache key and the tags the core knows it by. */
  start(key: string, tags: string[]): void;
  /** It answered (or failed). */
  finish(key: string): void;
  /** Somebody waits for it; call the result when they stop. */
  wait(key: string): () => void;
}

/**
 * `cancel` gets the tags to stop, at most once per turn of the event loop. `abandoned`
 * is told each key nobody waits for any more (to drop it from the cache). `defer` runs a
 * callback after the current work: a view that goes away and comes straight back
 * (React's StrictMode does that to every effect in development) keeps its query.
 */
export function createInflight(cancel: (tags: string[]) => void, abandoned: (key: string) => void, defer: (fn: () => void) => void = (fn) => setTimeout(fn, 0)): Inflight {
  const entries = new Map<string, Entry>();
  // The newest query sent under each tag. An older one with the same tag was already
  // replaced in the core, and cancelling the tag now would stop the newer one.
  const latest = new Map<string, string>();
  let stopping: string[] | null = null;
  const stop = (tags: string[]) => {
    if (!tags.length) return;
    if (stopping) return void stopping.push(...tags);
    stopping = [...tags];
    defer(() => {
      const all = stopping!;
      stopping = null;
      // A tag taken again since then belongs to a query somebody wants.
      const free = [...new Set(all)].filter((t) => !latest.has(t));
      if (free.length) cancel(free);
    });
  };
  const forget = (key: string, e: Entry) => {
    entries.delete(key);
    const own = e.tags.filter((t) => latest.get(t) === key);
    for (const t of own) latest.delete(t);
    return own;
  };
  return {
    start(key, tags) {
      entries.set(key, { tags, waiting: 0, done: false });
      for (const t of tags) latest.set(t, key);
    },
    finish(key) {
      const e = entries.get(key);
      if (!e) return;
      e.done = true;
      forget(key, e);
    },
    wait(key) {
      const e = entries.get(key);
      if (!e || e.done) return () => {};
      e.waiting++;
      let released = false;
      return () => {
        if (released) return;
        released = true;
        e.waiting--;
        defer(() => {
          if (e.done || e.waiting > 0 || entries.get(key) !== e) return;
          const own = forget(key, e);
          abandoned(key);
          stop(own);
        });
      };
    },
  };
}
