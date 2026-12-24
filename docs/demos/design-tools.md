# Design tools: test script for a Mac

The launch parts of stages 10 and 11: one colour picker, zoom and pan, right-click menus,
and moving page tabs. The browser tests (`ui/e2e/v19design.spec.ts`) cover all of it in
Chromium. This script is for what only a Mac shows: a trackpad pinch, the system's own web
view, and the menu bar.

## Before you start

- **Start the app with its own state and documents folders**, from a terminal:
  `XDG_STATE_HOME=<folder>/state XDG_DOCUMENTS_DIR=<folder>/documents <path to>/charted.app/Contents/MacOS/charted open`.
  **Reopening charted from the Dock, Finder or Spotlight loses them** and runs on the real
  Recent list, settings and documents. If the app quits, start it from the terminal again.
- Open the sample (*Explore the sample*) and leave it on *Sales overview*.
- One line per step: **pass**, **fail** (what happened instead) or **not tried** (why).

## 1. Zoom and pan

1.1 At the end of the page tabs' row: −, a percentage, +. ⌘0 shows 100%, ⌘+ and ⌘−
(with and without Shift) step, ⌘9 fits the page. The toolbars and panes never change size:
if they do, the web view took the key.

1.2 **Pinch on the trackpad** with the pointer on a card's number. The number stays under
the pointer, in and out. Nothing else in the window grows. ⌘ and two-finger scroll does
the same; two fingers alone scroll.

1.3 Stop at about 200%. Within a moment text and chart lines are sharp. Screenshot.

1.4 Hold Space and drag: the page moves, no visual does. Let go: a drag on empty canvas
draws a selection box again. A mouse with a middle button: drag with it.

1.5 At 200% and again at 50%: drag a card, resize it by a corner, drag a field from
Fields onto the empty canvas, click a bar. Each happens where the pointer is. Undo it all.

1.6 After zooming only, the title has no unsaved dot and ⌘Z does not undo a zoom.

1.7 The percentage's menu: *Fit to window* is ticked when it fits. ⌘3 (Model): ⌘+, ⌘−
and ⌘0 zoom the diagram there.

## 2. Right-click menus

2.1 Right-click, two-finger click and Control-click a chart: the chart is selected and one
menu opens (not the web view's own with *Reload*). On a bar it has the drill items first.

2.2 Right-click empty canvas, then a page's tab: each has a menu of its own.

2.3 Click a visual, press Shift+F10 (Fn on some keyboards): its menu. Arrows, Return,
Escape work; after Escape the visual is still selected.

2.4 The menu bar while the report is open: Edit has *Copy formatting*, *Paste formatting*
and *Page*; View has *Zoom in*, *Zoom out*, *Actual size*, *Fit to window*, *Focus mode*
and *Show as a table*; File has *Export data*. ⌘+ and ⌘0 are drawn next to theirs.

## 3. Page tabs

3.1 *New page* twice. Drag the last tab to the front: a line shows where it lands. ⌘Z puts
it back. Press Escape in the middle of a drag: nothing moved.

3.2 Click a tab, press ⌥→ and ⌥←: it moves and keeps the keyboard. Delete the pages.

## 4. Colours

4.1 Select a chart, *Format* > *Title* > *Text color*. The picker has *Theme default*, the
report theme's colours with their shades, *Another color* and a hex field. There should be
**no eyedropper** on a Mac; say so if there is one, and whether it works.

4.2 Choose a colour close to the background: a warning with the contrast, in the picker and
under the setting. *Theme default* takes both away.

4.3 Reopen it: the colour is under *Recent colors*, also in *Themes* > *Customize current
theme…* and in conditional formatting.

4.4 Drag in the colour area: the page follows. Close the picker and press ⌘Z.

## Send back

The lines, the screenshot, the macOS version, and whether it was a trackpad or a mouse.
