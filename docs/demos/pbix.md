# Opening a .pbix on a Mac: test script

charted opens `.pbix` files with their data. That was built and checked on Linux: every
row of eight public samples arrives, and the pages draw. Nothing has been run on a Mac,
and nothing has been compared with Power BI. This script does the first, and helps with
the second if you have access to Power BI.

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
state and Documents folders, and the test's recent files are not there. Quit such a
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
    the project it made in Documents to the Trash.

## 4. Against Power BI

Only with a Power BI account. Upload a sample to the service, or open it in Power BI
Desktop.

15. Compare three cards and one table total per sample. Write down which agree. Keep the
    numbers out of the repository.

## Afterwards

```sh
unset XDG_STATE_HOME XDG_DOCUMENTS_DIR
rm -rf "$T"
```
