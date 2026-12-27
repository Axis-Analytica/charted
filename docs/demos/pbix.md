# Opening a .pbix on a Mac: test script

charted opens `.pbix` files with their data. That was built and checked on Linux: every
row of eight public samples arrives, and the pages draw. Nothing has been run on a Mac,
and nothing has been compared with Power BI. This script does the first, and the second
if you have access to Power BI (parts 4 and 5).

## Before you start

- **Warn the person at the Mac before a GUI run:** it takes over the keyboard and the
  mouse until it ends.
- Build this branch and use the bundled app (`bin/build`).
- Write the results to a file: one line per numbered step with **pass**, **fail** (what
  happened instead) or **not tried** (why).
- **Never commit a sample, a screenshot of one, or a number from one.**

### A state folder of its own

The test keeps charted's settings, recent files and network permissions away from the
person's own:

```sh
T=$(mktemp -d /tmp/charted-pbix.XXXX)
mkdir -p "$T/state" "$T/docs" "$T/files"
export XDG_STATE_HOME="$T/state" XDG_DOCUMENTS_DIR="$T/docs"
APP="/path/to/charted.app/Contents/MacOS/charted"
"$APP" &
```

**Start the app this way every time.** Opened from the Dock, the Finder or by
double-clicking a project, it does not get these variables: it uses the person's own
state and projects folders, and the test's recent files are not there. Quit such a
window and start again from the same terminal.

### The files

Microsoft's public samples. They are Microsoft's: read them, don't pass them on.

```sh
B=https://raw.githubusercontent.com/microsoft/powerbi-desktop-samples/main
curl -L -o "$T/files/Store Sales.pbix" "$B/powerbi-service-samples/Store%20Sales.pbix"
curl -L -o "$T/files/Corporate Spend.pbix" "$B/new-power-bi-service-samples/Corporate%20Spend.pbix"
curl -L -o "$T/files/Revenue Opportunities.pbix" "$B/new-power-bi-service-samples/Revenue%20Opportunities.pbix"
```

[Microsoft's page about the samples](https://learn.microsoft.com/en-us/power-bi/create-reports/sample-datasets)
describes them, if a link has moved.

## 1. Open

1. On the Welcome screen, choose *Open a Power BI project* and pick `Store Sales.pbix`. It
   opens within a few seconds. Note the time and, from Activity Monitor, the peak memory.
2. The import report opens. Its first lines say that the data is as of the file's last
   refresh. Every other line has a next step.
3. Close the report. Go through the pages: charts and cards show data. The maps are
   missing, which the report said. So is any field the report says a visual lost.
4. Data view: *Store* and *Sales* have rows. Scroll to the end of the longest table.
5. Drop `Corporate Spend.pbix` on the window. It opens in the same way.
6. Its data came from an Excel file on someone else's computer: a bar says the source is
   missing, and the tables have rows all the same.

## 2. Work with it

7. *Refresh*. The tables keep their rows.
8. Edit a calculated column's formula, and undo. The old values return.
9. Click a bar in a chart: the other visuals follow. Clear it.
10. Save. Quit (⌘Q). Start again **from the terminal**, open it from the recent files: the
    pages show the same numbers.
11. Quit, delete the project's cache (`rm -rf "$T"/docs/charted/*/.cache`), and open it
    again. Same numbers.
12. *File → Save as bundle…*, and open the `.chartedz`. Same numbers.
13. *File → Export Power BI project…*. It finishes. With Power BI Desktop at hand (on
    Windows), it opens there.

## 3. The Finder

14. Double-click a `.pbix`. If the system offers charted, it opens; if not, say so. This
    window uses the person's own state folder (see above): quit it afterwards, and move
    the project it made in `charted` in your home folder to the Trash.

## 4. Against Power BI

Only with a Power BI account. Upload a sample to the service, or open it in Power BI
Desktop.

15. Compare three cards and one table total per sample. Write down which agree. Keep the
    numbers out of the repository.

## 5. The look, against the Power BI service

The person at the Mac signs in to the service in a browser; don't sign in for them, and
don't type a password. Upload the three samples to *My workspace*. Open each report in
*Reading view* beside charted, with charted in reading view too and both pages fitted to
the window.

**Screenshots of the samples stay out of the repository**, those of Power BI too: keep
them in `$T`, outside the clone, and don't attach them to a pull request or an issue.
Describe a difference in words.

16. On every page, look at:
    - the page's background, and where each visual stands and how large it is;
    - titles and subtitles: there or not, size, weight, colour, alignment;
    - text that is cut, scrolls, or is much smaller than in Power BI;
    - borders, backgrounds and rounded corners;
    - colours of series, bars and slices; the legend's place;
    - axes: titles, units, gridlines; data labels: which ones, units;
    - tables and matrices: lines, headers, totals, column widths. No number may be cut.
17. *Store Sales*, three pages. Also: the card's bar at the side and the smaller values
    under it; line charts by month, which have a point for each month; the gauge's value and ends; the matrix's expand buttons, total row and
    widths (charted widens a column whose number doesn't fit).
18. *Corporate Spend*, two pages and a hidden tooltip page. Also: the slicers drawn as
    buttons; the four cards in a row; the smooth line; the data bars in the matrix.
19. *Revenue Opportunities*, two pages and a hidden tooltip page. Also: the treemap, the
    donut and the matrix on the second page.
20. In each, does a title or subtitle show that Power BI doesn't draw, or the other way
    round? charted guesses there when the file doesn't say. So it does for a table's title
    (none), and the size of a matrix's expand buttons.

### Known: don't report these

The import report has the full list for each file (step 2). In short:

| Where | Known difference |
|---|---|
| All | Maps, shape maps and decomposition trees are missing. Fonts that the Mac doesn't have are replaced; the browser may have others. Shadows and padding are missing |
| All | Colours by a rule on bars and columns: charted has the theme's colour. The new card's layout, and cards for each value of a field, differ |
| All | A slicer on a date hierarchy shows only its first level, and dates that are missing get no (Blank) |
| All | Tables and matrices: the outline's style, and looks of one level of subtotals |
| Store Sales | No analytics lines on charts, and no detail in line labels. |
| Corporate Spend | Borders, transparency and labels set for one series; gaps between columns; a title taken from a measure; how many slicer buttons stand in a row |
| Revenue Opportunities | The number in the middle of the donut; the treemap's layout |

Write down every other difference: sample, page, visual, what Power BI shows, what charted
shows. If one of the known ones is worse than the table makes it sound, say that too.

## Afterwards

```sh
unset XDG_STATE_HOME XDG_DOCUMENTS_DIR
rm -rf "$T"
```
