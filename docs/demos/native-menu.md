# Native chrome on a Mac: test script

Launch stage 5: charted's own menu bar, quit and close owned in one place, and one title
area. None of the macOS code has run on a Mac yet. It was type-checked for macOS from
Linux and its logic is unit-tested, but menus, key equivalents and the title bar can only
be seen on a real one. This script is for a session that drives the GUI itself: it presses
keys, reads menus through System Events, clicks menu items through accessibility and
takes screenshots. It cannot do real drags from the Finder, and nothing here needs one.

What the browser tests already cover is in `ui/e2e/nativechrome.spec.ts`; how it is built
is in [ARCHITECTURE.md](../ARCHITECTURE.md), "Keys, menus and leaving".

## Before you start

- **Warn the person at the Mac before a GUI run:** it takes over the keyboard and the
  mouse until it ends.
- Build this branch and run the bundled app (`bin/build`, then open the `.app`), not only
  `bin/dev`. Where a step behaves differently in the two, say so.
- **Start the app with its own state and documents folders,** so the run never touches
  the real Recent list, settings or the projects in `~/charted`:
  `XDG_STATE_HOME=<folder>/state XDG_DOCUMENTS_DIR=<folder>/documents <path to>/charted.app/Contents/MacOS/charted open`.
  Only an app started that way has them. Reopening charted from the Dock, Finder or
  Spotlight starts it without them, on the real folders. Several steps here quit the
  app: start it again from the terminal each time, and ask the person at the Mac not
  to reopen it themselves.
- Never sign out of Claude Code on the Mac (the session runs on that sign-in). The
  signed-out check in part 9 uses a throwaway `CLAUDE_CONFIG_DIR`.
- Write the results to a file the person can attach: one line per numbered step with
  **pass**, **fail** (what happened instead) or **not tried** (why), and the screenshots
  named by step number.
- Work in the sample (*Explore the sample* on the Welcome screen). "Make a change" below
  means: click the empty canvas, then *New page* in the page tabs. "Clean" means saved
  (⌘S, wait for the toast).

Reading and choosing menus:

```sh
# The menus (the first item is the Apple menu)
osascript -e 'tell application "System Events" to tell process "charted" to get name of every menu bar item of menu bar 1'
# A menu's items, with whether each is enabled
osascript -e 'tell application "System Events" to tell process "charted" to get {name, enabled} of every menu item of menu "File" of menu bar item "File" of menu bar 1'
# Choose an item
osascript -e 'tell application "System Events" to tell process "charted" to click menu item "Quit charted" of menu "charted" of menu bar item "charted" of menu bar 1'
```

## 1. The menu bar

1.1 With the app on the Welcome screen, the menu bar reads: Apple, **charted, File, Edit,
View, Insert, Arrange, Window, Help**. Screenshot it.

1.2 Each menu has exactly these items of charted's, in this order (`/` is a separator).
macOS adds some of its own, which are fine: *Start Dictation…*, *Emoji & Symbols* and
*AutoFill* under Edit; tiling and the window list under Window; a search field under Help.

| Menu | Items |
|---|---|
| charted | About charted / AI setup… · Themes… / Services / Hide charted (⌘H) · Hide others (⌥⌘H) · Show all / Quit charted (⌘Q) |
| File | New project… (⌘N) · Open project… (⌘O) · Open a bundle or Power BI project… · Open recent ▸ · Open the sample project / Save (⌘S) · Save as bundle… / Get data… · Refresh data · Close & Apply · Discard query changes… / Import Power BI project… · Import Apache Ossie model… / Export Power BI project… · Export Apache Ossie model… · Export to PDF… · Export data / Close window (⌘W) |
| Edit | Undo (⌘Z) · Redo (⇧⌘Z) / Cut (⌘X) · Copy (⌘C) · Paste (⌘V) · Select all (⌘A) / Delete · Duplicate / Copy formatting · Paste formatting / Page ▸ / Find in table / Manage roles… |
| View | Report view · Data view · Model view · Transform data / Panes ▸ · Layout ▸ / Zoom in · Zoom out · Actual size (⌘0) · Fit to window (⌘9) / Reading view · Focus mode · Show as a table / View as roles… · Stop viewing as roles / Column statistics · Column properties · Load query / Arrange the diagram / Themes… · Command palette (⌘K) / Enter full screen (⌃⌘F, which macOS draws as 🌐F on a keyboard with a globe key) |
| Insert | New visual ▸ (every type) · New page / New measure (⌘M) · New quick measure… · New column / New relationship… · New date table |
| Arrange | Align left · Align center · Align right / Align top · Align middle · Align bottom / Distribute horizontally · Distribute vertically / Bring to front · Send to back / Format painter · Edit interactions |
| Window | Minimize (no key) · Zoom / Bring all to front |
| Help | Keyboard shortcuts · Documentation / Report a problem… · Ideas and questions… |

1.3 On the Welcome screen these are disabled: Save, Save as bundle…, Refresh data, Close &
Apply, Discard query changes…, the Import Apache Ossie and all Export items, Undo, Redo,
Delete, Duplicate, Find in table, Manage roles…, everything in View from *Report view* to
*Fit diagram* except Layout, and everything in Insert and Arrange. These are enabled: New
project…, Open project…, Open a bundle…, Open the sample project, Get data…, Close window,
AI setup…, Themes…, Command palette, Keyboard shortcuts, Documentation, Quit charted. *Open
recent* is enabled only when there are recent projects.

1.4 *About charted* opens charted's own About dialog with the version and the notice about
    Power BI, in your language. Close it with Esc.

1.5 Open the sample. Now: the last File item reads **Close project** (⌘W); the four views
show ⌘1 to ⌘4 and *Report view* is ticked; under Panes, *Fields pane*, *Visualizations
pane* and *Filters pane* are ticked; under Layout the profile in use (*Standard*) is
ticked; *Open recent* lists the sample; Save is **disabled** (nothing changed).

1.6 There is no second menu named File, and no item named *Close Window* or *Quit* other
than the ones above, in any menu.

## 2. The menus follow the app

2.1 Make a change. Within a second: File > Save is enabled, and Edit > Undo reads
**Undo Add page** (or the name of the change you made) and is enabled. Screenshot the
open Edit menu.

2.2 Choose Edit > Undo from the menu (not the key). The page goes; Edit > Redo now names
the change and is enabled; Undo names the change before it, or is disabled.

2.3 ⌘2. View > Data view is ticked and Report view is not; everything under Panes is
disabled; Edit > Find in table is enabled and shows ⌘F. ⌘3: View has Zoom
in, Zoom out and Fit diagram (⌘0), all enabled, in place of the page's zoom. ⌘1 to go
back.

2.4 View > Panes > Bookmarks pane: the pane opens and the item is ticked. Choose it again:
it closes and the tick goes. No flicker of the menu bar while this happens.

2.5 View > Layout > Report + model: the layout changes and the tick moves. Switch back to
Standard.

2.6 *Layout* in the window's top bar > *Buttons and menus…*:
untick *Export to PDF…* under File menu. File no longer lists Export to PDF…. Tick it
again; it is back.

2.7 Arrange follows the selection: with nothing selected, all of it but Edit interactions
is disabled; with one visual, Bring to front, Send to back and Format painter are enabled;
with two, the six Align items too; with three, Distribute as well. Insert > New visual >
*Card* adds a card (undo it). View > Reading view is ticked while the reading view is open.

2.8 If the Mac's language can be switched to Danish for charted (System Settings >
General > Language & Region > Applications), the menus read Fil, Rediger, Vis, Indsæt, Arranger, Vindue,
Hjælp, and *Afslut charted*. Otherwise mark this not tried.

## 3. Quit always asks (the measured failure)

For each focus position below, with **unsaved changes**: press ⌘Q. Expected every time:
the dialog **Save changes before quitting?** with *Cancel*, *Quit without saving* and
*Save and quit*; the app stays open. Choose *Cancel* and go to the next position.

| Step | Put the keyboard here first |
|---|---|
| 3.1 | The page: click the empty canvas. |
| 3.2 | Fields pane: click its search box. |
| 3.3 | Format pane: click the empty canvas, then the *Format* tab, then the page's *Name* field. |
| 3.4 | DAX editor: click the empty canvas, ⌘M, click in the formula. (Escape afterwards.) |
| 3.5 | Data view (⌘2): click a cell in the grid. |
| 3.6 | Transform data (⌘4): pick a query, add a step with a dialog (*Replace values*), click a text field in it. (Cancel the dialog afterwards.) |
| 3.7 | Model view (⌘3): click the diagram. |
| 3.8 | Agent pane (⌘I on the report view): click the request box. |
| 3.9 | Command palette open (⌘K), keyboard in its search box. |

3.10 The same nine positions, choosing **charted > Quit charted** from the menu instead of
the key. Expected: the same dialog every time. (Before this stage 3.3, 3.4, 3.6 and every
menu case quit at once.)

3.11 In the dialog choose *Quit without saving*: the app quits. Start it again and open
the sample: the change is not there and **no** *Restore* banner is offered.

3.12 Make a change, ⌘Q, *Save and quit*: the app quits. Reopen: the change is there.
Undo it and save.

3.13 With nothing unsaved, ⌘Q from position 3.3 and from 3.4: the app quits at once, no
dialog. Same from the menu item.

3.14 While a slow action runs (open the sample's *Sales overview* page and press ⌘Q the
moment it starts drawing, with unsaved changes): the dialog still appears, and the app
neither hangs nor crashes on quitting. Run it three times.

## 4. ⌘W closes the project, from any focus

4.1 With unsaved changes, press ⌘W from positions 3.1, 3.2, 3.3, 3.4 and 3.6. Expected
every time: **Save changes before closing?** with *Cancel*, *Don't save* and *Save*, never
the quitting dialog. *Cancel* each time. (Before this stage 3.2 to 3.6 asked about
quitting.)

4.2 File > Close project from the menu: the same dialog. *Don't save*: back on the Welcome
screen, the window still open.

4.3 Open the sample again (clean). ⌘W from 3.3 and from 3.4: straight to the Welcome
screen, no dialog, the app still running. (Before, from a text field the window closed
and the app exited.)

4.4 On the Welcome screen File's last item reads **Close window**. ⌘W there: the window
closes and charted quits (one window, so nothing is left to keep running).

## 5. The window's close button

5.1 With unsaved changes, click the red close button. Expected: **Save changes before
quitting?**; *Cancel* keeps everything.

5.2 With nothing unsaved, the red button closes the window and the app quits.

5.3 **Needs a real hand, and has never run on a Mac** (it was a known gap until the
shell learned to answer macOS's own "should the app terminate?"; that code could only
be type-checked from Linux). Each of these with unsaved changes, started from the
terminal as above:

- a. Right-click the Dock icon > *Quit*. Expected: charted stays open, its window comes
  forward, and **Save changes before quitting?** appears. *Cancel* keeps everything.
- b. The same, then *Save and quit*: charted quits and the change is on disk. Again with
  *Quit without saving*: it quits and the change is not there on reopening.
- c. Dock > *Quit*, *Cancel*, then Dock > *Quit* again: the question appears again.
- d. Dock > *Quit*, leave the question on screen, Dock > *Quit* a second time: charted
  quits (it never refuses twice in a row; a *Restore* banner offers the changes on
  reopening, then *Discard*).
- e. With nothing unsaved, Dock > *Quit* quits at once.
- f. With the window minimized and unsaved changes, Dock > *Quit*: the window comes back
  with the question.
- g. With unsaved changes, Apple menu > *Log Out…* and confirm: the log-out is
  cancelled ("charted cancelled logout" or similar) and the question is showing. (Save
  everything else on the Mac first. Skip if the person would rather not.)
- h. ⌘Q, the menu's Quit and the red button behave as in parts 3 and 5.1 (unchanged).

If charted still quits without asking in (a), say so and say what the terminal printed
(it prints "couldn't hook the system's quit" when the method could not be added). If it
crashes at start, that is this change too: send the crash report.

## 6. Asking before another project replaces this one

With unsaved changes in the sample each time:

6.1 ⌘N. Expected: **Save changes before closing?** first. *Cancel*: no New project dialog.

6.2 ⌘N, *Don't save*: the New project dialog opens. Cancel **it**: you are still in the
sample and the change is still there (nothing was discarded yet).

6.3 File > Open project… : the same question; *Don't save*; cancel the folder picker; the
change is still there.

6.4 File > Open recent > another project (make one first with ⌘N if there is none): the
question; *Save*: the sample is saved and the other project opens.

6.5 File > Import Power BI project…: the question; *Cancel*.

6.6 With nothing unsaved, ⌘N opens the New project dialog at once.

## 7. Keys that work from any focus, once each

7.1 With unsaved changes, press ⌘S from 3.3 (Format *Name* field) and from 3.4 (DAX
editor): each time one *Saved …* toast appears and File > Save becomes disabled. (Before,
nothing happened there.)

7.2 ⌘K from 3.3 and 3.4 opens the command palette. ⌘1 to ⌘4 switch views from the Fields
search box.

7.3 Nothing fires twice. Each of these must happen exactly once per press:
- ⌥⌘P on the canvas: the frame-time readout appears (twice would show and hide it). Press
  again to hide it.
- ⌘Z after two separate changes: one change is undone, not both.
- ⌘D with one visual selected: one copy, not two.
- ⌘N: one dialog; Escape closes it and none is left behind.
- ⌘S: one toast.
- ⌘W with changes: one dialog; after *Cancel* none is left.

7.4 ⌘M on the canvas opens the formula bar for a new measure and the window does **not**
minimize. From a text field ⌘M does nothing. Window > Minimize minimizes; click the Dock
icon to bring it back.

## 8. The Edit menu: text and canvas

8.1 Fields search box: type `abc`. Edit > Undo reads plain **Undo** and is enabled, and
Edit > **Redo** is disabled (nothing has been undone yet). Press ⌘Z: a character (or the
word) goes from the box; the report is untouched, and Redo is now enabled. ⇧⌘Z puts it
back. Choose Edit > Undo from the menu: the same; Edit > Redo from the menu puts it back.
Then, holding ⌘ down throughout: Z, then ⇧Z. The text must come back (Redo's key works
only while its item is enabled, so the item has to follow quickly). If ⇧⌘Z ever does
nothing right after an undo, record it: that is a fail.

8.2 In the same box: select the text, ⌘C, click at the end, ⌘V: the text is doubled. ⌘A
selects it, ⌘X cuts it. The same four through the Edit menu's items.

8.3 DAX editor (⌘M): type `Total = 1 + 2`, ⌘Z undoes typing in the editor; ⌘A, ⌘C, then
⌘V twice pastes. Edit > Undo chosen from the menu undoes in the editor too. Escape.

8.4 Canvas: select a visual. ⌘C then ⌘V: a copy appears (one). Edit > Undo reads **Undo
Paste visual**. ⌘Z removes it.

8.5 Canvas, visual selected, choosing from the **menu**: Edit > Delete removes it (Undo
brings it back); Edit > Duplicate makes one copy. Edit > Copy then Edit > Paste: record
whether Copy is enabled and whether a copy appears. (This path is the least certain; the
keys in 8.4 are what matters.)

8.6 Click the empty canvas, nothing selected: Edit > Delete and Duplicate are disabled.

## 9. The Agent pane when the chosen agent is signed out

Needs Codex installed and signed in as well as Claude Code. If it is not, mark 9.2 not
tried and do 9.3.

9.1 Quit charted. Start it from a terminal with an empty configuration for Claude Code, so
that its own check says "not signed in" without signing anything out:
`CLAUDE_CONFIG_DIR=$(mktemp -d) /Applications/charted.app/Contents/MacOS/charted`.

9.2 Open the sample, ⌘I. With Claude Code selected in the picker, a notice in the pane
reads **Claude Code isn't signed in, so it can't answer requests.** with *Set up AI…* and
*Use Codex*; the request box is still there. *Use Codex*: the notice goes and the picker
reads Codex.

9.3 Without another agent ready, the pane instead shows that the chosen agent isn't
signed in, with *Check again* and *Set up AI…* (as before this stage). It names the
agent the picker shows: *Codex isn't signed in* if 9.2's *Use Codex* was pressed, or
on a fresh state folder where the picker chose Codex by itself; *Claude Code isn't
signed in* with Claude Code chosen.

## 10. One title area

10.1 With a project open: the title bar shows the project's name once. Inside the window
the top bar starts with undo, redo and *Save* and ends with *Command palette*, *Layout*
(with *Standard*), Help and *Export*. It has **no** logo, project name, unsaved dot, File button
or close (X) button. Screenshot.

10.2 Make a change: the title reads `<name> — Edited`. Save: `<name>` again.

10.3 View > Enter full screen (and ⌃⌘F): the window goes full screen, the top bar and all
panes stay usable, the menu bar appears when the pointer is at the top. The same again
leaves full screen. In full screen the item reads **Exit full screen**, and **Enter full
screen** again after leaving, whichever way the window got there: the menu item, ⌃⌘F,
or the green button (try all three, both directions). macOS shows the item's key as 🌐F
on a keyboard with a globe key; ⌃⌘F works all the same. For scripts: the window's
`AXFullScreen` attribute read false in full screen on macOS 26, so judge by the window's
size and the missing title bar.

10.4 Quit in full screen with unsaved changes (⌘Q): the dialog appears.

10.5 Quit, reopen: the window comes back where and as large as it was.

## What to send back

The results file, the screenshots, and for every **fail**: the focus position, the key or
menu item, what happened, and whether it was the bundled app or `bin/dev`.
