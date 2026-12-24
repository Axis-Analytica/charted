# Small wins: test script for a Mac

The launch parts of stage 19: exporting a visual's data, column widths, and *Show SQL*.
The browser tests (`ui/e2e/v19wins.spec.ts`) cover them in Chromium. This script is for
what only a Mac shows: the save panel, Excel and Numbers, the trackpad and the clipboard.

## Before you start

- **Start the app with its own state and documents folders**, from a terminal:
  `XDG_STATE_HOME=<folder>/state XDG_DOCUMENTS_DIR=<folder>/documents <path to>/charted.app/Contents/MacOS/charted open`.
  **Reopening charted from the Dock, Finder or Spotlight loses them** and runs on the real
  Recent list, settings and documents. If the app quits, start it from the terminal again.
- Open the sample (*Explore the sample*). On a new page add a **table** of Category,
  Region and Total Sales, and a **matrix** of Category and Region by Year with Total Sales.
- One line per step: **pass**, **fail** (what happened instead) or **not tried** (why).

## 1. Export data

1.1 Right-click the table, *Export data…*, CSV, *Choose where to save…*. The Mac's save
panel opens with a name ending in `.csv`. Save. A message says how many rows and where.

1.2 Open it in Excel or Numbers: one line per row of the table, full numbers, no total.

1.3 The same as *Excel workbook*. In Excel, Total Sales is a number with its currency
format. Look at Get Info and say if macOS complains about the file.

1.4 Click a bar on another visual, or set a slicer, then export: only those rows.

1.5 Export the matrix: Category, Region, Year and Total Sales in columns, whatever is
expanded.

1.6 Cancel in the save panel: no message and no file. Then choose a file that exists:
macOS asks before replacing it.

1.7 If you have a large project: a table of its most detailed rows, exported to Excel.
*Cancel* on the message stops it, and the folder has no new file.

## 2. Column widths

2.1 Point at the right edge of a column's header: the pointer changes and a line shows.
Drag with the trackpad. The edge follows the pointer, and the visual doesn't move.

2.2 ⌘Z puts all of it back in one step.

2.3 Drag Total Sales as narrow as it goes: it stops while every number is whole.
Double-click its edge: it fits. Double-click a text column you made narrow: it fits.

2.4 Zoom to 50%, then 200% (⌘− and ⌘+): the edge is still under the pointer.

2.5 With the table selected, press Tab to an edge: ← and → move it a little, with ⇧ more,
Return fits.

2.6 In the matrix, drag one year: all years change together. Save, close and reopen the
project: the widths are still there.

## 3. Show SQL

3.1 Make a measure with variables, for example
`Share = VAR Mine = [Total Sales] VAR Everything = CALCULATE ( [Total Sales], ALLSELECTED ( Product[Category] ) ) RETURN DIVIDE ( Mine, Everything )`,
and put it in the matrix.

3.2 Right-click a cell, *Show SQL…*. *At* names that cell. The first value is the cell's,
and Mine divided by Everything gives it.

3.3 Choose another row under *At*, then *The whole visual*: the values follow.

3.4 *Copy SQL*, then paste it into a text editor.

3.5 Open the measure in the formula bar, change it without saving, and press the button
with `</>`. The values are those of the text as typed. The measure itself is unchanged.

3.6 *Security* > *View as roles*, if the project has roles: the window says whose view it
is, and the values are that role's.
