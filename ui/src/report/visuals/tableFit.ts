// Which scroll bars a table or matrix needs. Left to the web view, a table that all but
// fits gets both: one bar takes room (ten pixels or so where a mouse is used, or where
// macOS is set to always show them), which makes the other one necessary, and the empty
// margin around the table counts as something to scroll to. A headline row of 78 pixels
// in a box of 84 then lost its numbers behind two bars.
//
// The rule: a table that is no larger than its box has no bar. The margins give way
// first, the far one before the near one, so the text stays in line with the title. The
// room a bar takes comes out of the slack in the columns (or rows), never out of a value.
// A table that is really larger scrolls as it always did, at the widths it was given.

/** The margins around a table that has room (report.css has the same). */
export const MARGIN = { top: 4, end: 8, bottom: 8, start: 8 };

export interface Size {
  width: number;
  height: number;
}

/** A table in its box, as far as fitting goes. All in the report's own pixels. */
export interface Fitted {
  /** The box, bars and all. */
  box: Size;
  /** The table as large as it wants to be. */
  table: Size;
  /** The thickness of a scroll bar here; 0 where they lie over the content. */
  bar: number;
  /** Its columns have widths of their own, and may have room to give. */
  sized: boolean;
  /** Its rows, and the space above and below the text in each. */
  rows: number;
  rowPad: number;
  /** Draws the table this wide if its values allow it, and says how large it became. */
  squeeze(width: number): Size;
  /** Takes this much off the top and the bottom of every row, and says how high it became. */
  flatten(by: number): number;
}

export interface Fit {
  /** Whether it scrolls sideways, and down. */
  across: boolean;
  down: boolean;
  top: number;
  end: number;
  bottom: number;
  start: number;
  /** The table's width, when it isn't the one it wants. */
  width?: number;
  /** What is taken off the top and the bottom of every row. */
  give?: number;
}

const between = (n: number, most: number) => Math.max(0, Math.min(most, n));

export function fitTable(t: Fitted): Fit {
  const wide = t.table.width > t.box.width;
  let size = t.table;
  let give: number | undefined;
  /** Whether the rows can give so much that the table is no higher than `high`. */
  const lower = (high: number) => {
    // Browsers lay out in 64ths of a pixel.
    const by = Math.ceil(((size.height - high) * 32) / Math.max(1, t.rows)) / 64;
    if (by > t.rowPad) return false;
    const height = t.flatten(by);
    if (height > high) return t.flatten(0), false;
    give = by;
    size = { ...size, height };
    return true;
  };
  // A pixel or three over many rows is not worth a bar.
  const over = size.height - t.box.height;
  let down = over > 0 && !(over < MARGIN.top && !wide && lower(t.box.height));
  for (;;) {
    let start = MARGIN.start;
    let width: number | undefined;
    let across = wide;
    const room = t.box.width - (down ? t.bar : 0);
    if (!wide && size.width + start > room) {
      if (t.sized) {
        size = t.squeeze(room - start);
        width = room - start;
      }
      start = between(room - size.width, MARGIN.start);
      // Not a pixel to give: then there is something to scroll to.
      across = size.width > room;
      // Narrower columns can break a header in two.
      if (!down && size.height > t.box.height) {
        down = true;
        continue;
      }
    }
    if (across) {
      if (width !== undefined) size = t.squeeze(t.table.width);
      const high = t.box.height - t.bar;
      if (!down && size.height > high) down = !lower(high);
      const top = down ? MARGIN.top : between(high - size.height, MARGIN.top);
      return { ...MARGIN, across, down, top, bottom: down ? MARGIN.bottom : between(high - size.height - top, MARGIN.bottom), give };
    }
    const top = down ? MARGIN.top : between(t.box.height - size.height, MARGIN.top);
    return {
      across,
      down,
      top,
      bottom: down ? MARGIN.bottom : between(t.box.height - size.height - top, MARGIN.bottom),
      start,
      end: between(room - start - size.width, MARGIN.end),
      width,
      give,
    };
  }
}
