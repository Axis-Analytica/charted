# The toolbar: test script for a Mac

Launch stage 8, second half: a toolbar with words on it, a top bar with Export and Help,
named views, and two new menus in the Mac's menu bar. The browser tests
(`ui/e2e/toolbar.spec.ts`) cover widths, keyboard and right to left in Chromium. This
script is for what only a Mac shows: the real web view, its fonts, and the menu bar.

## Before you start

- **Start the app with its own state and documents folders**, from a terminal:
  `XDG_STATE_HOME=<folder>/state XDG_DOCUMENTS_DIR=<folder>/documents <path to>/charted.app/Contents/MacOS/charted open`.
  **Reopening charted from the Dock, Finder or Spotlight loses them** and runs on the real
  Recent list, settings and documents. If the app quits, start it from the terminal again.
- Open the sample (*Explore the sample*) and leave it on *Sales overview*.
- One line per step: **pass**, **fail** (what happened instead) or **not tried** (why).

## 1. The report view, window about 1500 wide

1.1 The top bar reads, from the left: undo, redo, *Save*; then at the right *Command
palette ⌘K*, *Layout Standard*, a question mark, *Export*. No File button (it is in the
menu bar). Screenshot.

1.2 Under it: *Get data*, *Refresh* | *New visual*, *New measure* | *Themes*, *Edit
interactions*, *Security*, *Reading view* | ⋯ and at the right *Panes* and four toggles,
three of them on: Filters, Visualizations, Fields. No word is cut or blurred. Screenshot.

1.3 Click a card. The middle becomes *1 selected*, *Duplicate*, *Format painter*, *Edit
interactions*, *Order*. The page did not move or resize. ⋯ now has Themes, Manage roles,
View as roles and Reading view. Screenshot.

1.4 Shift-click two more cards: *3 selected*, and *Align* with eight icons. Click *Align
bottom*, then press Escape: nothing is selected. ⌘Z undoes the alignment.

1.5 *New visual* > *Slicer* adds a slicer. ⌘Z.

1.6 Click the *Filters* toggle: the pane goes and the toggle is drawn off. Click it again.
Close *Visualizations* with the X in its header: its toggle goes off too. *Panes* >
*Visualizations pane* brings it back, with a tick. *Panes* > *Bookmarks pane* opens it;
close it from its header.

1.7 *Reading view*: the toolbar is replaced by *Reading view* and *Edit report*. Go back.

1.8 *Refresh*: a short "Refreshing…", and the numbers stay the same.

## 2. Narrow windows

2.1 Make the window as wide as half the screen, then drag it slowly narrower and wider
again. Buttons lose their words or move into ⋯, one at a time, and come back. Nothing is
ever cut off, doubled or flickering. Screenshot at half the screen with nothing selected
and with three cards selected.

2.2 At half the screen, ⋯ has everything missing from the toolbar, by name.

2.3 Full screen (⌃⌘F) and back: the toolbar fits each time.

## 3. The other views

3.1 ⌘2 (Data): *New column*, *Find in table*, and at the right *Load query*, *Column
statistics*, *Column properties* as toggles. Turn each on and off.

3.2 ⌘3 (Model): *New relationship*, *New date table*, *Arrange*, and the zoom at the right.

3.3 ⌘4 (Transform): the step menus, *Discard changes* and *Close & Apply* (off until
something changes). At half the screen the last menus are sections under ⋯.

## 4. Keyboard and VoiceOver

4.1 If *Keyboard navigation* is on (System Settings > Keyboard), Tab to the toolbar: one
Tab stop. The arrow keys move along it, Home and End go to its ends, Space presses a
button, and Tab leaves. F6 goes from bar to bar.

4.2 With VoiceOver (⌘F5) on the *Fields* toggle: it is read as *Fields pane*, a toggle
button, selected. On *Align left*: its name, in the group *Align*.

## 5. The menu bar

5.1 It reads charted, File, Edit, View, **Insert**, **Arrange**, Window, Help. The items
are in [native-menu.md](native-menu.md), part 1.2.

5.2 With three cards selected, choose Arrange > Align top from the menu. ⌘Z.

5.3 ⌘M with the canvas clicked opens the formula bar. ⌘M in the Fields search box does
nothing.

## 6. Themes and languages

6.1 In *Themes*, try Pine, Evergreen, Graphite and Ember: toggles that are on can be told
from those that are off in each.

6.2 With charted in Danish, then in Arabic (System Settings > General > Language & Region
> Applications), look at 1.2, 1.4 and 2.1 again. In Arabic everything is mirrored and
menus open under their buttons. Screenshots.

## Send back

The results, the screenshots, the macOS version, and what you looked for and didn't find.
