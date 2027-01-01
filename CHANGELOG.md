# Changelog

The format is [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and versions
follow [Semantic Versioning](https://semver.org/). Entries up to 1.7.0 were written
afterwards from the Git history and the docs.

## [Unreleased]

### Added

- *Start from an idea*: say in a few words what a business does and what you'd like to know, on the
  Welcome screen. With an agent, it asks a question or two, suggests the tables, and then makes
  them with rows, measures and a first page. Without one, charted names the closest of 16
  ready-made models, from a café to a charity: you see its tables, change what you like, and get
  a page that is already filled. The rows are made up and marked so.
- Made-up rows keep to the sizes a schema gives: `CHECK (Price BETWEEN 2 AND 9)`, or
  `CHECK (Price >= 2 AND Price <= 9)`. A table whose key lists its values has one row for each,
  and its prices rise in the order of the list.
- A map: countries, or the states of nine countries, colored by a value or with a bubble each, and
  places with a latitude and a longitude. It knows places by name, by code and in the language
  charted is in, says which it didn't find, and a click on one filters the page. The shapes are
  part of charted (from Natural Earth), so nothing is fetched and no place leaves the computer.
  Power BI's maps come in as this one, and it goes back as an Azure map.
- Eight more themes: Clay, Lagoon, Blush, Honey and Ink are light; Midnight, Plum and Carbon are dark.
- Small pictures drawn by measures: *New quick measure* makes a sparkline, a progress bar, a bar
  with a target mark, or an arrow for up or down on last year, in a color of your choice. Put
  one in a table or a matrix beside what it is about. They are ordinary DAX measures that write
  SVG, which Power BI draws in its tables too.
- An image can show the picture a measure writes, so one large graphic of your own design
  follows slicers and clicks in other visuals. Drag the measure to *Picture from data*.
- The agent designs such pictures on request. It is told whether each one draws, and if not,
  why, and never what is in it while it may not see data.
- The whole interface can be made larger or smaller, from 80% to 200%: with Ctrl+=, Ctrl+- and
  Ctrl+0 while the keyboard is in a pane, a list, the data grid or a dialog, or in *Settings*.
  On the report page and the model diagram those keys zoom just that, as before. This computer
  remembers the size. PDFs are made at the usual one.
- Drag Report, Data, Model or Transform from the left bar onto the page to open it there, on the
  left or the right, beside what is shown. The × on the second view closes it. *Layout* has the
  same choices without dragging.
- *Settings* and *About* at the bottom of the left bar. Settings (Ctrl+, too) shows the theme, the
  agent, the folder for new projects and updates as they are set now. The folder and the daily
  look for updates change right there; themes and AI setup open. All are still where they were.
- Changes in Transform data that weren't applied are asked about before the project is closed or
  replaced, and before charted quits or updates: apply and save, leave without them, or cancel.
  They used to go without a word, as saving doesn't include them.
- The Visualizations pane can list the visuals by name, or by name with what each is good for
  ("Ranking, or groups with long names"), as well as by icon. The buttons beside its search
  switch, and this computer remembers which. The search finds those words too: *over time*.
- The Agent pane opens in the Data, Model and Transform data views too, from the toolbar or with
  Ctrl+I, and stays open between views. A request says which table, column, relationship or
  query you have open, so "this table" is enough.
  *Column statistics* in the Data view had that key: it is Ctrl+Shift+I now.
- The agent can make new tables in Transform data: from another query's result, to group, filter
  or combine it while the first stays as it is, or typed in with values you give it. Like its
  other changes there, they are a draft until you press Apply.
- While charted made up every row in a project, the agent can see its pages, rows and values
  without *Let the agent see data*, and so correct what it built. The Agent pane says so and
  can turn it off. It stops at once when anything else comes in, also during a request
  ([PRIVACY.md](docs/PRIVACY.md)).
- Calculated tables can start with `VAR … RETURN`, unless a variable uses a measure or
  `CALCULATE`.
- An agent is told of variable names Power BI refuses when it saves a measure, not only at the
  export.
- charted looks for a newer version of itself, at most once a day, and says so in a corner of
  the window. Nothing is downloaded or installed until you choose to, a download is refused
  unless charted's makers signed it, and unsaved changes are asked about before the restart.
  *Check for updates…* (Help, or the charted menu on a Mac) looks at once and has the switch to
  turn the daily look off. Copies from Homebrew, winget, pacman, a `.deb` or the `.msi` are told
  where their update comes from. The request says nothing about you
  ([PRIVACY.md](docs/PRIVACY.md)). It starts working with the first release made with a
  signing key.
- Packages for more Linux systems: a `.deb` and an AppImage, for x86_64 and aarch64 (Ubuntu
  22.04, Debian 12 and newer).
- Get data from PostgreSQL connects first and lists the tables and views you can read, by
  schema, to choose one or several from. Schema and table names are no longer typed in.
- When a refresh or a load needs a database password or a connector, charted asks for it and
  goes on. A password the server refuses can be entered again.
- A gallery of sample reports, from the Welcome screen, the File menu and the command
  palette: an executive summary, sales against target, a budget variance, a support desk and
  the Harbor & Pine sales page. Each answers one question, and names the idea behind its
  design and where that idea is from. Every one passes the export check with nothing to say,
  which a test holds.
- *Use as a template* puts a sample's page and measures on other tables: *Start from a
  schema* opens with the sample's tables to change, says which visuals find their fields
  before anything is created, and keeps the place of those that don't.
- *Export Power BI template (.pbit)…*, in the File and Export menus and the command palette, and
  `charted export pbit`: a report as one file to hand over, with a sample of its rows and a
  choice between those and the real source. The dialog says first what looks different in Power
  BI, what Power BI will ask, and whose rows the file would hold. Rows of your own data stay
  out: made-up rows take their place, or none, unless you choose them, tick that everyone who
  gets the file may read them, and press a button that says so. On the command line that is
  `--rows made-up`, `--rows none` or `--include-real-rows`. Power BI Desktop opens such files with
  their sample rows; the real source hasn't been tried there.
- The DAX editor warns of a variable whose name Power BI doesn't accept, such as `top`, `key` or
  one with a letter outside a to z, and suggests another (`_top`). The formula still works in
  charted. The export report names them too: in Power BI the measure would show an error.
- An export report: before a Power BI project is written, the export dialog lists what
  Power BI will show differently or not at all, by page and visual, with what to do about
  it, and what makes Power BI refuse the model, such as a measure with the name of a column
  of its table. `charted export pbip` prints the same, and `--check` prints it without
  writing. A test tries every setting of every visual: each is carried or named.
- *Start from a schema* on the Welcome screen, in the File menu and in the command palette:
  paste `CREATE TABLE` statements (PostgreSQL, SQL Server, MySQL, Snowflake) or a plain list
  of tables and columns, check and correct the types and relationships charted read, and
  start a project whose tables hold made-up rows that fit. What can't be read is named with
  its line, and nothing is run. The rows are marked as made up in every view for as long as
  they are. Agents have it as the tool `start_from_schema`, and the command line as
  `charted start-from-schema`.
- The Welcome screen has three equal ways in, starting without data, from a file or from
  Power BI, and shows the recent projects without scrolling in a laptop's window.
- *Export data* writes every row of a visual to CSV, Excel or Parquet, with no row limit,
  under the filters, slicers, selections and roles that apply to it. Values are written in
  full, not as displayed; Excel keeps the number formats and goes on to further sheets
  past 1,048,576 rows. A long export can be cancelled, and leaves no half-written file. In
  a CSV, text that a spreadsheet would run as a formula gets an apostrophe in front; the
  dialog says so and can turn it off.
- Columns of tables and matrices are made wider and narrower by dragging their edge or
  with the arrow keys, and a double-click fits the content. The widths are saved with the
  report, undone like any change, and go to Power BI on export. A column of numbers stops
  at its widest number.
- *Show SQL* on a visual's right-click menu and in the formula bar: the query behind a
  visual or a measure, and the value of each `VAR` for the row, cell or point you choose.
- Right-clicking a cell of a matrix offers drill-through for its row and column.
- Zoom and pan on the report page: Ctrl/Cmd with +, -, 0 (actual size) and 9 (fit to
  window), a pinch or Ctrl and the wheel about the pointer, dragging with Space or the
  middle button, and a control at the end of the page tabs. The zoom is not saved in the
  report and is not an undo step.
- Right-click menus on visuals, the empty canvas and page tabs, also with the Menu key and
  Shift+F10. Page tabs are moved by dragging, or with Alt and the arrow keys, and undone.
- One colour picker wherever a colour is chosen: the report theme's colours with lighter
  and darker shades, hex, recent colours, an eyedropper where the web view has one, back to
  the theme's default, and a warning when a colour is hard to see on its background.
- A toolbar with words on it in every view, in place of the report's row of icons: get
  data, refresh, new visual and new measure first, then the report's tools, or the tools
  for the selected visuals (duplicate, order, align, distribute, format painter), then
  the panes. In a narrow window the least used go into a *More* menu; nothing is cut off.
- Panes go anywhere around the page. Drag one by its header, with a preview of where it
  lands: to the left, the right or the bottom, before or after another pane, onto another
  pane to share its place as tabs, or anywhere else to float; Escape cancels. The same
  moves are in a menu on the handle in each header, for the keyboard, and are said to a
  screen reader. The agent's layout tools know them too. *Reset pane layout* is in that
  menu, the *Panes* menu and the *Layout* menu.
- Refresh data is a command: on the toolbar, in the File menu and in the palette.
- The top bar has *Export* and *Help* menus. Documentation, *Report a problem* and *Ideas
  and questions* moved from File to Help.
- The views on the left have names, panes close from their own header, and the *Panes*
  menu ticks the ones that are open. Bookmarks, Selection and Sync slicers open there.
- The Mac's menu bar has *Insert* and *Arrange* menus and everything the toolbars have.
- The toolbar and the top bar are one Tab stop each, with the arrow keys inside.
- Area, stacked area and 100% stacked area charts. Power BI's area charts now come in as
  area charts instead of line charts; projects imported before are unchanged.
- More of a Power BI report's look comes across, and goes back on export: titles (colour,
  bold, italic, alignment, size, font, background), visual backgrounds and borders, text
  box text, slicer headers, axis titles, button text and pictures. A report without a
  theme of its own gets Power BI's colours, and visuals have a border only where Power BI
  draws one. The import report counts the settings that didn't come across, by kind.
- Pages have a background and a wallpaper: a colour, a picture and a transparency, set
  under Format with nothing selected. Those of a Power BI report come in and go back on
  export, so white text on a dark page can be read.
- Buttons and shapes look as they did in Power BI: fill and outline with transparency,
  text colour, size, font and alignment, corners, icon colour, a picture in a button, and
  a button's hovered and pressed colours. All of it is in the Format pane.
- A colour for one series, bar or slice, and for a card's value and label with their size,
  font and decimal places. These come across from Power BI too, and visuals of reports
  from before 2019 have no background unless they say so, as Power BI draws them.
- Axes can have a range, a title of their own, units and decimals, and text and gridlines
  of any size, colour and style; legends stand on any side, centred or not; data labels
  have a position, colour, font and units; slicers have colours and text sizes. All of it
  comes across from Power BI and goes back. Labels that would overlap are left out, and
  labels on bars are dark or light as the bar needs.
- Text sizes in a theme file are read as points, as Power BI has them. They were read as
  pixels, so text sized by a theme is now a third larger.
- Tables and matrices can have colours, fonts and lines for headers, values, totals and
  subtotals, and a width, alignment, units, decimals and colours for one column. These
  come across from Power BI, and so does conditional formatting of cells: gradients,
  rules by number and data bars.
- Text laid out for a font this computer doesn't have no longer loses words. A text box
  from Power BI is drawn smaller when it would overflow (to 60% at the least, then it
  scrolls), card values, button text and titles too; the size in the file stays as it was.
  Text boxes made in charted have it as a setting, off. The fonts that stand in for Segoe
  UI (Light, Semibold and Bold too), Tahoma, Georgia and Times New Roman are drawn at the
  width of the real ones, DIN and Arial look for closer matches first, and a text box in
  the theme's own title or text font is drawn in it.
- More of the newest Power BI reports: subtitles, the new card's reference labels and
  accent bar, button slicers as tiles, a gauge's value and labels, width, markers, style
  and smoothing of lines, and a matrix's fixed column width and expand buttons. All are in
  the Format pane.
- Every visual can have a title, a background colour with transparency, a border colour
  and rounded corners, and the Format pane takes any colour, not only the theme's.
- A new Welcome screen: *Open a Power BI project* is the main action, with the sample's
  page drawn in the current theme, a place to start from a file, and a link to the
  documentation.
- Get data: one dialog with a drop zone, recent files, a searchable list of sources and
  a preview of the first rows with the detected types. *Load* brings the data in;
  *Transform first* opens the query editor on it. With no project open, the first file
  names a new one.
- Drop a CSV, Excel, JSON or Parquet file on the window to open it in Get data. A
  dropped Power BI project asks you to choose it in the file dialog (the window gets a
  dropped file without its folder).
- The import report says what to do next for every line, and offers to open Transform
  data when the next step is there.
- `.pbix` and `.pbit` files open as charted projects, with their pages, visuals, measures,
  tables, relationships and the data the `.pbix` holds, as of its last refresh in Power
  BI. The rows stay until a refresh or an edited query loads newer ones, and calculated
  columns and tables keep Power BI's values until something they read changes. The import
  is one way (charted doesn't write `.pbix` files) and has not been checked against Power
  BI itself. A file that can't be opened (encrypted, connected to a model elsewhere, or of
  an unsupported kind) says why and what to do.
- Power BI's automatic date tables work: `Sales[Date].[Month]` in measures and calculated
  columns, and date hierarchies on axes, in matrices, slicers, filters and bookmarks,
  with drilling, in the file's language. The hidden tables stay out of sight, a date
  column shows its hierarchy in the Fields pane, and all of it goes back on export.
- AI setup: a card for each agent says whether it is installed and signed in, opens its
  maker's install page and its own sign-in, and tests it.
- *About charted*, in the Help menu and the Mac's app menu: the version, and that charted
  is not affiliated with or endorsed by Microsoft.
- FIRSTNONBLANK and LASTNONBLANK, and KEEPFILTERS around an iterated table.
- A measure can name a column of its own table without the table, as in
  `SUM ( [Amount] )`.
- Power BI imports bring bookmarks (page, filters, slicer choices, sorting), slicer
  choices, more kinds of filter conditions, and visuals inside groups. Reports in the
  older format also bring their custom theme, visual filters, sorting, renamed fields and
  tooltip and drill-through pages. Filters that can't be read are listed in the import
  report; before, they were left out without a word.
- macOS (universal `.dmg`, ad-hoc signed) and Windows (a setup program, and an `.msi`)
  builds from the release
  workflow, with native title bars, the system's theme and language, and the system
  keychains. No release carries them yet.
- DAX checked against Power BI with a conformance harness, and more functions: date and
  time, statistical aggregates, math, text, information and bit functions.
- FORMAT with Power BI's format strings: the named formats, custom number formats
  (sections, scaling commas, exponents, literal text), custom date and time formats, a
  computed format string and the locale argument. The same engine formats in the
  queries and in the reference interpreter. Not yet checked against Power BI.
- IFERROR, ISERROR and ERROR. An error raised while an iterator inside IFERROR reads
  its rows is not caught and fails the visual (docs/KNOWN-LIMITS.md).
- JSON columns in the query editor: parse, expand to columns or rows, and move to a new
  table.
- A security policy, a privacy statement, a code of conduct and third-party licences.
- App themes: Pine (the new default off Omarchy), Evergreen, Harbor, Paper, Graphite,
  Ember and Orchid restyle the whole app and the reports that follow it, with a theme
  gallery that previews as you point. *Match system* follows light and dark mode.
- The sample opens on a designed *Sales overview* page, with measures that compare with
  the year before.
- Cards can show a change under the value (a second measure, up or down, good or bad),
  with the label above and the value at the start.
- macOS: charted's own menu bar (charted, File, Edit, View, Window, Help). Its items
  follow the app: Undo names the change it would undo, Save is off when nothing changed,
  and the menus are in your language. *Open recent* lists your projects.
- *Open project* (Ctrl+O, ⌘O) and *Open the sample project* work with a project open.
- The Agent pane says when the agent you chose is signed out while another one is
  ready, and offers that one.
- Part of a text box's text can have a colour, size and font of its own, written in the
  text as `[small print]{color=#777777 size=12}`. Headings and notes from Power BI keep
  theirs, and go back with them.
- Pictures in tables and matrices: a column or a measure with the data category *Image URL*
  whose value holds the picture (`data:image/…`, as measures that write SVG do) is drawn as
  one, at a height set under *Grid*. Measures have a data category in their properties, and
  keep it on import and export. A picture at a web address isn't fetched; the import report
  says where that, or a picture outside a table or matrix, shows as text.
- The axis of a line or area chart has a type: a scale, which goes by its numbers or dates,
  or categories, which can be sorted.
- A scatter chart can have several fields under *Values* and drill down them.
- On a Mac, `.pbix` and `.pbit` files can be opened with charted from the Finder. Power BI,
  where there is one, stays the default.

### Changed

- What an agent's request cost reads "about $1.19 at API prices", and says when pressed that your
  own plan can cover it. It was a bare amount.
- Panes begin in new places: Visualizations and Filters on the left, Fields on the right and the
  agent along the bottom, where a page leaves room. Bookmarks, Selection and Sync slicers open as
  tabs with Fields. Whoever moved, resized or closed a pane keeps their layout, and so does every
  profile saved under a name; *Reset pane layout* gives the new one.
- New projects, samples and imports go in `charted` in your home folder on every system, not in
  Documents, which OneDrive (and on a Mac, iCloud) often uploads. *Change…* in New project, or
  *Folder for new projects…* in the File menu (on a Mac, the charted menu), chooses another
  folder for good, and charted says when that one is uploaded. Projects you already have stay
  where they are, and in the recent list. `XDG_DOCUMENTS_DIR`, set in the environment, still
  counts; on Linux the documents folder of `user-dirs.dirs` no longer does.
- Windows: charted's settings, recent projects and fonts have a folder of their own,
  `%LOCALAPPDATA%\io.github.axisanalytica.charted\state`, apart from the program. The first
  start brings the old ones over. Agents then start a new conversation.
- Windows: the setup programs have charted's icon and pictures.
- A new mark: a pair of axes with a point on them, on the app's icons, in the title bar, on
  the Welcome screen and on the website.
- The headline numbers of the Harbor & Pine page are tables of one row instead of cards:
  Power BI's card has no change beside its value. The export has nothing to say of the page.
- A Power BI export looks more like the report in charted. It says the text sizes,
  gridlines, axis titles and other defaults that differ from Power BI's, and a report
  without a theme is exported in the theme it is seen in.
- These now work in an exported report, where they were only kept for charted: filters by
  condition, Top N on a visual and the last days, weeks, months or years; what a slicer has
  chosen; bookmarks' filters, choices and sorting; edited interactions; tooltip pages;
  average, min, max, constant and trend lines; the settings of KPIs and page navigators; a
  gauge's limits; the columns of small multiples; a scatter chart's axis titles and
  gridlines; how a slicer selects; a picture's description.
- Filters and Visualizations start as tabs in one place, with Fields beside them, so the
  page has 60% of a 1440-pixel window instead of 46%. The agent opens along the bottom,
  and Bookmarks, Selection and Sync slicers on the left. This is for new layouts and ones
  whose panes were never touched; the others stay as they were. A closed pane opens where
  it was last.
- Slicers with thousands of values are quick: the list draws only the rows in view, so
  5,000 values search, select and clear in well under a second instead of 5 to 13 s.
  The list follows the keyboard (arrows, Home, End, Page Up and Down, Space), and
  Shift+click or Shift+Space picks a range.
- Visuals filtered by hundreds or thousands of chosen values query several times
  faster.
- A report with no theme of its own follows the app theme. Off Omarchy that was a fixed
  dark or light palette with square corners; it is now Pine or Evergreen with round
  ones. Under Omarchy nothing changes: charted still follows the desktop.
- A visual's border shows without its background (they were tied together).
- Quitting and closing always ask about unsaved changes. Ctrl+Q, Ctrl+W and Ctrl+S (⌘ on
  a Mac) work wherever the keyboard is, including the DAX editor and text fields in the
  Format pane, and so do Ctrl+N, Ctrl+K and the view keys.
- New project, Open, a recent project and Import ask before replacing a project with
  unsaved changes. *Don't save* discards them only once the next project opens.
- Ctrl+W on the Welcome screen closes the window (not under Omarchy).
- macOS: the window's top bar no longer repeats the project's name and the File menu;
  the title bar says "— Edited" when there are changes. ⌘M is *New measure* everywhere;
  Minimize is in the Window menu.
- macOS and Windows: the top bar's *Close project* button is gone (it sat under the
  window's own close button on Windows). Use the File menu or Ctrl+W.
- Leaving a report page stops its queries that haven't answered yet, and saving writes
  only the files that changed.
- The documentation is reorganised: a short handoff, and separate pages for the
  architecture, traps and known limits.
- "Let the agent see data" is now stored with your user settings. Turn it on again for
  projects where you had it on.
- The agent runs in a folder in charted's state folder, not inside the project. An
  agent conversation from 1.7.0 or earlier stays visible, but a follow-up starts a new
  session with the agent.
- A line or area chart over numbers or dates goes by their order whatever it is sorted by,
  as in Power BI; sorting it from its menu makes the axis one of categories.
- An axis of months or years names them so (*Jan 2024*, *2024*), not by their first day.
- Labels beside a bar chart can take two fifths of its width before they are cut (90 pixels
  before).

### Fixed

- A measure that filters the date of a table of sales or subscriptions could show the total of
  all rows in every row, as in "running at the end of the month":
  `CALCULATE ( COUNTROWS ( Subscriptions ), ALL ( 'Date' ), Subscriptions[Start] <= LastDay )`. Where
  a relationship to a calendar used that date, its filter cleared every other filter on the table.
  Only a calendar's own date does that now.
- A formula with a long chain of variables that build on one another could take all the
  computer's memory and bring it down. charted now works out each long part once, so such a
  formula takes little memory. Anything that would still be too large is refused, and says so.
- charted leaves three quarters of the computer's memory to other programs while it works on
  data, and uses the disk for what doesn't fit. It took up to four fifths before.
- `IFERROR` and `ISERROR` missed some errors inside a sum, a comparison or a power, and an error
  that a blank was multiplied or divided by: `ISERROR ( [Sales] + ERROR ( "x" ) )` was false.
- Applying changes in Transform data keeps the tables the project got since they were begun. A
  table made meanwhile, and even saved, was deleted. Where a query was changed in both places
  nothing is applied, both are kept, and charted says which query it is. A query that another one
  reads by now isn't deleted, which left a project that couldn't be refreshed.
- Applying changes in Transform data, and Refresh, change everything or nothing. With a new column
  named like a measure, or with a name too long for a field, the rows were replaced and the rest
  then failed. Such a column gets a name that is free.
- Unsaved work that charted offers to restore stays on offer until you answer. An edit made before
  that took its place.
- A page of a sorted or filtered table that is read during a refresh no longer ends in an error.
- Opening, closing or moving a second view, on either side, keeps what is being written in the first, and a formula
  that isn't saved yet is still there when you come back to its view.
- With two views open, Undo and Redo act on the one last used.
- A narrow second view keeps all its buttons in reach: its × is in the toolbar, not over it.
- Enter in the search of the visuals adds the visual with that name, or whose name begins
  so: *KPI* added a card.
- *Details…* beside Updates in Settings shows what is known, and asks nobody.
- The Data view shows the new rows when a calculated table or column changes while it is open. The
  old rows and their number stayed, and a table sorted or filtered by a calculated column could
  keep the old order or the wrong rows.
- After a refresh the Data view asks again for everything it shows. Column statistics, the count of
  different values and an open filter menu could stay on the old rows when there were as many new
  ones. The text in the search box stays, as do the sort, the filters and a formula being written.
- An agent looking at a query, or drafting a change to one, no longer has charted contact the web
  address or database it reads: what is loaded says which columns it has.
- *Apply* and *Discard* on an agent's draft are about the draft you were shown, and the question
  names its queries. An agent in a terminal could change it before you answered. A draft you
  discarded, or of a request you stopped, doesn't come back.
- Two queries an agent drafts can't have one name in capitals and small letters outside English
  (*Ærø* and *ærø*), which couldn't be applied. A typed-in table it sends in the wrong form is
  refused; it ended the agent's connection.
- A loss too small for its decimals is shown as nothing, without a minus: "0.0%", not "-0.0%". It
  had one wherever a visual sets its own decimal places or display units, in a KPI's distance from
  its target, and for nothing divided by a negative number. The sample's changes on last year
  have no plus then either.
- Closing a project while one of its queries ran, and opening it again at once, could damage its
  cached data.
- A project whose cached data is damaged opens, and loads the data again from its sources. It
  couldn't be opened at all.
- A Power BI export to a folder with an earlier one no longer keeps what only that had: visuals
  deleted since came back, and data files stayed when the new export was to leave them out. Files
  charted didn't write, or that somebody changed, are never deleted: the export names them and asks
  for a new folder.
- A bundle saved inside the project's folder no longer has the bundle before it in it, with files
  removed since.
- Changes in Transform data that weren't applied no longer show up in the next project opened.
- `LOOKUPVALUE` works out its alternate result under the filters of the place it stands in, not of
  the whole table.
- An answer with values isn't given to an agent once *Let the agent see data* is turned off, also
  when it was on as the agent asked.
- The command palette runs the command that is highlighted when the list changes under it.
- Calculation items that each use the one before several times are refused once they grow too long.
- Query changes an agent drafted no longer undo changes of yours applied after the draft was made.
  A query you both changed is named, and neither version is lost. While Transform data has changes
  of yours that aren't applied, the agent's wait for them.
- A Power BI report that charted exported and someone changed in Power BI comes back with those
  changes. Filters, fields, places, names, pages and bookmarks came back as charted had written
  them.
- A filter on a total, such as *Sum of Amount is greater than 100*, is exported as one. It went
  to Power BI as a filter on each row, without a word. Where Power BI has no such filter the
  export report names it.
- A project whose folder is only partly there (still synchronising, say) no longer loses report
  pages or queries with the next save. One without its report's index isn't opened, and says why.
- When charted ends unexpectedly after *Close & Apply* and before a save, the project opens with
  the rows of its saved queries, and the new ones are offered with the other unsaved changes.
- A project from someone else can't make charted write or delete outside its folder through a link.
- With *Let the agent see data* off, an agent no longer gets a column's values joined into one
  text (`CONCATENATEX`), or the text of a Power Query that charted keeps, which can have rows
  written in it.
- A DAX variable with `RELATED`, used inside other rows, could read the wrong row. It is an error
  now. So is a variable that needs a row in front of a calculated table.
- A total under a filter that blank values pass (*is blank*, *is not*) adds up the rows shown, and
  a blank category among the first of a Top N filter is kept.
- Saving, exporting to Power BI and importing no longer take many seconds on a slow or busy
  disk (an external one, or one with a virus scanner). They waited for the disk after every
  file, with the window at a standstill. They now wait once, and you can go on working
  meanwhile; a save that takes a moment says so on its button. An export or import over a
  large report is several times faster on any disk.
- A save that is interrupted, by a power cut say, no longer leaves a project half old and half
  new. charted finishes it when the project is next opened. If a file can't be written because
  the disk is full, or it is read-only or locked by a program such as OneDrive or Dropbox, the
  save says which and why, and changes nothing.
- An export to Power BI that was interrupted can't be mistaken for a whole one, and a new
  folder is left empty when one fails. The same goes for opening a bundle.
- On a Mac, a project on a USB stick or another disk formatted as exFAT opens from its folder.
  charted took the hidden files macOS puts there for a second project.
- Saving a bundle of a project without changes no longer changes the project's manifest.
- Power BI files bring more across:
  - Top N filters, *is in the last* … filters with today included, dates written as the second
    they are in, and conditions on a measure or a total now filter. They came in without
    filtering, so totals were too high.
  - Tables without rows (homes for measures, empty tables, DirectQuery tables) no longer have
    each column listed as damaged. The import report says which tables are DirectQuery and
    therefore empty, and no longer counts calculation groups as tables without data.
  - The report names the fields a visual lost, and why: no place for them (tooltips), not in the
    model, or worked out by the visual itself (*Show value as*). It also names bookmarks with
    a slicer choice that isn't read, and calculation items with a format of their own.
- A calculation item that uses another one of its group, such as *YoY* built on *PY*, gave the
  measure itself in place of the other item: a change of 0 and a share of 100%.
- A filter on a value in a table or a matrix: totals and subtotals add up the rows it keeps.
  They added up all rows, or disappeared when the total itself didn't pass the filter.
- A Top N filter keeps all that tie for the last place, as TOPN does.
- DAX: `VALUES` and other tables of one cell can stand where a value is needed; CONTAINS,
  ISONORAFTER, ISAFTER and USERCULTURE; SELECTCOLUMNS with columns that keep their names;
  DATEADD of LASTDATE or FIRSTDATE; VAR inside a table expression; the sum and average of days
  between dates; DIVIDE by a number written as text. Functions charted doesn't have are told
  from misspelt ones.
- A card with the first or last date of a column showed a number of milliseconds.
- After a Refresh, visuals could go on showing the rows from before it.
- A slicer's title uses the width it has, and two lines where there is room.
- An agent asking about a page no longer gets the pictures on it as text.
- The tails of letters in a card's text are no longer cut.
- Made-up rows fit more schemas: they use the values a column's comment lists, spread over every
  month, and have bookings before visits, customers who leave and say why, rent that is late,
  and little scrap.
- A measure that gives a date is written as a date in cards and charts, not as "1,795.4B".
- An axis of whole numbers no longer repeats them, and the number above the highest column is no
  longer cut.
- An agent's first page takes the place of a new report's empty one.
- Edits no longer wait for the disk. Each one waited until its recovery copy was safely
  written, a tenth of a second or more, and far longer when the disk was busy. The copy is now
  written behind the edits.
- A click on a selected visual counts when the mouse moves a little between press and release.
  A pixel lost the click, and two moved the visual.
- An agent asked about a project that had been moved failed at every request, because it
  looked for the conversation of the old folder. It starts a new one.
- PostgreSQL, tried for the first time on real servers:
  - After a column changed on the server, Refresh and previews missed it, failed, or showed
    wrong values without an error, until charted was restarted. They now read the table as it is.
  - `money` and columns of a domain type loaded as text, and arrays, enums, intervals and
    composite values as types charted doesn't have. They load as numbers, dates and text.
    `infinity` dates load as blank.
  - A wrong password couldn't be corrected. Cancelling the password or download question
    asked it again at once.
  - A project whose database can't be reached opens, with those tables empty and a banner
    that offers Refresh. It used not to open at all.
  - A server that doesn't answer is given up on after 10 seconds.
  - Errors say what is wrong (the server's name, the port, the password, the database, the
    table, the right to read it) and what to do, in your language.
- What a first look at exports in Power BI Desktop showed otherwise than charted: tables whose
  columns were a little too wide got scroll bars over their numbers; rows, headers and totals
  had the colour of a card on the page, or the page's on a card; five small charts in a row
  had an empty row under them; tables without widths stayed narrow; `$302.6K` was `$0.30M` and
  `$620.3K` was `$620K`; donuts were ordered and coloured by name; corners were square. An
  export now says what charted draws. What each fix rests on is in `docs/pbir-shapes.md`.
- A template (`.pbit`) that was opened in charted can be exported as one again.
- Power BI export: with a date table whose relationships use a number, such as DateKey,
  everything about last year was blank in Power BI as soon as a year was chosen.
- `charted export pbit`: Power BI Desktop refused every file, and the sample could leave out
  whole products or regions.
- Tables and matrices that fit their box no longer get scroll bars where bars take room (a
  Mac with a mouse, or set to always show them). They covered the headline numbers of the
  sample reports. A bar that is needed no longer brings the other one with it.
- Text and borders on a page zoomed in past 100% are sharp in the Mac app, as the charts
  already were.
- Quitting, closing or opening another project right after a save waits for the save
  instead of asking about changes that are being saved. If the save fails, or something was
  changed meanwhile, it asks as before.
- Made-up rows agree with each other, so a sample used as a template, or a page on a schema,
  starts with believable numbers. A target or budget is near what it is for, this year near
  last year, costs below prices, and most tickets are answered in time; sales against target
  used to open 73% behind. Tables of teams, departments and people have names, not codes,
  and a template picks its units by the numbers. The rows now end with the last whole month.
- An agent's filter takes numbers, true or false and dates as well as text (a year as 2025,
  not only "2025"). A list of decimal numbers, which matched nothing, now filters, and a value
  the column can't have is refused in words that say what it holds.
- Power BI export: the colour of a line (a chart's only one) went unseen, how see-through an
  area is and the constant line of bar charts weren't exported, and the filter pane and every
  other row of a table could be unreadable beside a dark page. A button without a tooltip no
  longer has Power BI's "Click here to follow". Every filter says its type, and a gradient
  what a blank cell is, as in Power BI's own files.
- A Power BI export names a base theme, as Power BI's own files do, and a report from Power BI
  keeps the one it had. Titles are the theme's colour in a dark report, a legend has no name
  before it, and the space around the page is the page's colour, as in charted.
- The export report names text that is higher than its box, which Power BI scrolls.
- Power BI import: data bars and colour scales whose colours nobody had picked were left out,
  and buttons and shapes in one of the theme's shades lost it. The newer relative date slicer
  comes in as a relative one, not a list.
- Themes: the theme in use no longer flashes between two cards the pointer goes across,
  nor when one is chosen.
- The DAX editor's suggestions: the chosen one was white on a pale row in the light themes,
  and no theme showed which one it was; the last row was cut through.
- *Transform data*: the buttons of the chosen step, and the end of the *Name* box, were cut
  off at the edge of the window.
- A number in thousands or millions keeps the dollar sign and the plus of a format like
  `+\$#,0;-\$#,0`: "+$232K" and not "232K".
- A bar below zero is round at its own end and has its label past that end, not at zero.
- A calculated column an agent adds has the type of its expression, instead of always text,
  so its numbers can be summed.
- A text box with one line of 10,000 characters or more shows it as it is. A line of marks
  without end could stop the window for seconds.
- Power BI export: the alignment of headers and columns in tables, what a pie chart's labels
  say, the bookmark icon and how a picture fits were written in words Power BI doesn't know,
  or that mean something else there. Pictures are written as resources of the report.
- Power BI import: a picture set to stretch comes in stretched, not fitted, and a page
  background "Normal" comes in fitted, as Power BI draws it. Edited interactions and
  bookmarks' filters that have names come across.
- Many-to-many relationships filter. They were kept but ignored, so numbers across one were
  wrong. As in Power BI, a row counts once however many rows match it, and rows without a
  match are in the total only. This follows Microsoft's documentation; it hasn't been compared
  with Power BI yet.
- A one-to-one relationship no longer counts as two paths between its tables, which refused
  another relationship that met it.
- `CALCULATE ( …, FILTER ( ALL ( Product ), … ) )` replaces the filters on Product, and a filter
  over several columns loses only the ones another filter replaces. Both could give wrong
  numbers, for instance `FILTER ( Product, … )` around a measure that iterates categories.
- `ALL ( Product )` no longer clears the filters on a table that also filters Product.
- New in DAX: ISCROSSFILTERED, CROSSJOIN, DATATABLE, ROW, and tables with columns of several
  tables as filters.
- A table held in a DAX variable can be used inside CALCULATE and iterators, with the rows it
  had where it was defined (`VAR _top = TOPN ( 5, … ) RETURN SUMX ( VALUES ( … ), CALCULATE (
  [Sales], _top ) )`). It was the commonest reason a measure of a Power BI report didn't work.
  `IN` takes a table too, and GENERATE is evaluated.
- In an iterator, the filters of a CALCULATE replace the current row for a measure inside it:
  `SUMX ( VALUES ( T[c] ), DIVIDE ( [Sales], CALCULATE ( [Sales], ALL ( T[c] ) ) ) )` gave each
  row's own value instead of the total.
- Iterating rows that are alike in every column no longer counts them twice in a nested
  iterator; a column `[x]` is not mistaken for a variable called x; SELECTEDVALUE and
  HASONEVALUE see filters the measure adds; and a rolling period with no dates in view is
  empty.
- Power BI's matrices come in with the rows open that were open there, one by one too, and
  with as many column levels; they opened collapsed. Scatter charts show the level that was
  chosen, not a point for each member of every field. Both go back on export.
- An area chart sorted by value ran backwards along its periods.
- A heading in a text box was body text in bold in an exported Power BI project.
- A matrix or table from Power BI without a title no longer gets one from charted, and a
  shape or picture less than 20 pixels high keeps its height: thin lines were bands.
- The value axis of a chart with a legend is titled by its value, not by two of its series.
- CONCATENATEX with an order expression lists tied values as Power BI does.
- DAX was compared with Power BI Desktop's answers to 650 more queries, for FORMAT, the error
  functions, table variables, GENERATE and CROSSJOIN. 4,198 of the 4,200 queries
  now agree; the other two are a quirk of Power BI's. Fixed on the way:
  - `TOPN ( 3, …, [Sales] )` gave every row when a slicer or CALCULATE filtered another column
    of the same table. It gives the top three. (Not in 1.7.0.)
  - Whole rows of a table as a CALCULATE filter also filter the tables they look up, and replace
    the filters there: `SUMX ( VALUES ( Product[Category] ), CALCULATE ( [Sales], FILTER (
    Sales, … ) ) )`, `FILTER ( ALL ( Sales ), … )` and `CALCULATE ( COUNTROWS ( Product ), Sales
    )` gave other numbers than Power BI. A table variable with such rows is no longer refused.
  - MEDIAN and PERCENTILE leave out a column's blank values, and FIRSTNONBLANK and LASTNONBLANK
    never give the blank one.
  - IFERROR and ISERROR take a division by zero for an error, and still don't catch an error in
    the rows of a SUMX inside them, as Power BI doesn't. They no longer hide the error of
    SAMEPERIODLASTYEAR or DATEADD over months that aren't next to each other.
  - FORMAT: a negative *Currency* is in brackets in en-US, *Medium Date* is `12-Mar-08`, `#.##`
    keeps its point, commas after the point don't scale, `mm:ss` starts with the month, `tt` is
    text, a fourth section isn't for blanks, TRUE is -1 as a number, and Spanish days are short.
- `.pbix` files saved in Power BI's newer layout come in with their data. Every value was
  blank before.
- Text on a panel of an imported report no longer hides behind it: visuals of the same
  layer are drawn in Power BI's order. Headings with two colours don't show `**`.
- A page of an imported report keeps the value of its drill-through filter, instead of
  showing everything.
- Small negative percentages are shown: -0.12% was shown as 0.00%.
- A number or date in a table or matrix is never cut at its column's width, as in
  "$5,057,6…": the column is drawn as wide as its widest number, totals included. The width
  that was set stays, and goes back on export.
- Imported tables and matrices no longer get a title Power BI doesn't draw, which pushed
  their headers down. Bars whose colours follow a rule charted can't bring in have the
  theme's colour, not the one under the rule. Small pies get smaller to make room for
  their labels, or have none, and never lines without text.
- Importing a Power BI project and exporting it again no longer loses queries. Power
  Query charted can't run is kept word for word and exported unchanged, and so are a
  table's partitions when it has several or one that isn't M, functions, parameters,
  staging queries, query groups, data sources and refresh policies. The import report
  lists them as kept, Transform data shows their M, and a query they use by name can't
  be renamed or removed. Nobody has opened such an export in Power BI Desktop yet.
- macOS: ⌘Q from the DAX editor, from a text field in the Format pane, or from the menu
  quit without asking about unsaved changes, and ⌘W from a text field asked about
  quitting instead of closing the project.
- Several results now match Power BI, such as TOPN ordering, gapped DATEADD and 64-bit
  integer text.
- Projects with a table that has only measures (no columns) can be refreshed, and such a
  table imports.
- A matrix without column fields showed no values.
- A calculated column that subtracts dates was blank when its type was a number.
- A file dropped on the window and then cancelled in Get data no longer leaves its copy
  in the project's `data` folder (repeated tries piled up `orders (2).csv`,
  `orders (3).csv`). The copy stays only when something is loaded from it.
- A message that repeats one already on screen replaces it; the same refusal twice no
  longer stacks two identical messages.
- macOS: View > *Enter full screen* reads *Exit full screen* while the window is in full
  screen, however it got there.
- macOS: Quit from the Dock menu, logging out and restarting ask about unsaved changes
  before charted goes, as ⌘Q does.
- macOS: in a text field, Edit > *Redo* is enabled only when there is typing to redo.
- The times in the Recent list ("4 minutes ago") follow the app's language; in Arabic
  they stayed English.
- macOS: search boxes no longer get the system's typing-suggestion bubble under them.
- A visual's query that was cancelled or replaced just as it started could run to its end
  in the background. It now always stops.

### Security

- On Linux, the libraries that speak to the desktop (D-Bus: zbus and zvariant) are updated for two
  published faults, by which another program on the same computer could stop charted.
- The release workflow signs what it builds when the certificates are there: the Mac app and
  its DuckDB library with a Developer ID, notarised, with the hardened runtime; the Windows
  installers and programs with Azure Artifact Signing. The keys are out of reach of pull
  requests and of the code that is compiled.
- Saving a bundle stops when a link in the project leads out of its folder, and names it. The
  bundle took the files there along, so a project from someone else could have made you
  send on files of your own.
- Importing a Power BI project or file no longer looks for data files on network paths it
  names (`\\server\share`): on Windows, looking is enough to contact that server and offer
  it your sign-in. The tables come in empty until you locate the file or refresh. Opening
  a project waits in the same way until you have done so for that project on this
  computer. That is kept outside the project, so a project someone sends can't claim it.
  Projects that already load files from a network path ask for one *Refresh* after the
  update.
- Data that came with a Power BI import is only read from the project's own folder.
  Cached data that holds views or macros, which charted never makes, is thrown away and
  loaded again.
- A crafted custom column formula could run SQL, including reading files, from a project
  or from an agent's draft that had not been applied. 1.7.0 and earlier are affected.
- A `.chartedz` bundle could plant a data cache, an agent conversation, the data access
  setting or agent hooks. Unpacking leaves these out and limits what it writes.
- Importing and exporting keep file paths inside their folders, and malformed or deeply
  nested input is refused rather than crashing charted.
- Updated `calamine`, `serde_json`, `url` and `cookie` for published advisories.

## [1.7.0] - 2026-10-31

### Added

- The agent looks at pages it builds, follows project instructions (`agent.md`), formats
  the whole report in one step and sets layer order.
- `charted mcp --project DIR`: the agent's tools with no window open.
- Fifteen bundled fonts, fonts you add, and markdown in text boxes and agent replies.

## [1.6.0] - 2026-10-31

### Added

- Layout profiles, docked and floating panes, side-by-side views and hideable buttons.
  The agent can set these too.

## [1.5.0] - 2026-10-31

### Added

- An agent inside the app (Claude Code or Codex) that builds pages and edits the model
  while you watch, with data access off by default and query changes as drafts.

## [1.4.0] - 2026-10-30

### Added

- Field parameters, calculation groups, roles with *View as*, what-if parameters, a
  theme editor and more of Power BI's theme files.

[Unreleased]: https://github.com/Axis-Analytica/charted/compare/v1.7.0...HEAD
[1.7.0]: https://github.com/Axis-Analytica/charted/compare/v1.6.0...v1.7.0
[1.6.0]: https://github.com/Axis-Analytica/charted/compare/v1.5.0...v1.6.0
[1.5.0]: https://github.com/Axis-Analytica/charted/releases/tag/v1.5.0
