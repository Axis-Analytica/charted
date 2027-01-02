# The shapes an export writes, and how each is known

For whoever changes the Power BI export (`crates/tmdl/src/pbir.rs`, `pbir/*.rs`). Power BI
takes a wrong property without a word and draws nothing, so what matters is where a shape
was seen. Best evidence first:

- **Drawn**: seen on screen in the Power BI Service, in reports made with another tool, or in
  Power BI Desktop, in charted's own (below).
- **In files**: in files Power BI wrote, not looked at on screen. Mostly the 59 `.pbix` and
  `.pbit` files of Microsoft's `powerbi-desktop-samples` (ten hold PBIR, the rest the older
  format).
- **Schema**: only in Microsoft's PBIR or theme schemas. The name exists; what it does wasn't
  seen.
- **Guess**: nothing says so.

Last gone through 2026-12-25. An export of every setting has 1,559 pairs of a visual type and
a property. Power BI's files have 805 of them on that type, and 449 more on another type. 207
were drawn only, 97 are in the schema only, and one is in a report not surely saved by Power
BI. Six of charted's own exports were first compared on screen on 26 and 27 December 2026: see
[below](#seen-in-power-bi-desktop-26-and-27-december-2026).

## The table

| What | How it is written | Known from |
|---|---|---|
| Visual types and roles | `TYPES` in `pbir.rs`. A scatter chart's *Details* is `Category`, a KPI's trend `TrendLine` | In files. Drawn too, but for `kpi` and `treemap`. `gauge`'s `MinValue` and `MaxValue` weren't seen |
| Small multiples | Role `Rows`, `smallMultiplesLayout.columnCount` and `rowCount` | In files, for five types. Drawn with `layoutType: 'custom'` and both: the grid as said. Without `rowCount` there are two rows |
| Fields | `Column`, `Measure`, `Aggregation`; a level as `HierarchyLevel` with its `Hierarchy` inside `Expression` | Drawn. The flat form of a level is refused |
| Sorting | `sortDefinition.sort`, `isDefaultSort` | In files, Drawn |
| Numbers | Sizes, widths and units end in `D`; counts, decimals and corners in `L` | In files. `D` for decimals works too (Drawn) |
| Keys in filters and selectors | Whole number `4L`, text `'a''b'`, `true`, `datetime'…'`, `null` | In files, Drawn. A number without its letter breaks the visual. `D` for a *Decimal* column is a Guess: measures of that type have `0M` |
| Filters | `type` always, also without a `filter` | In files: every one of about 400 |
| Conditions, Top N, *last n* periods | `pbir/conditions.rs` | In files |
| Drill-through page | `type: "Drillthrough"`, a `pageBinding` whose parameters name a page filter each | In files, Drawn |
| Tooltip page | `type: "Tooltip"`, hidden; on the visual `visualTooltip.type` is `'Canvas'` with `section` | In files, Drawn. `'ReportPage'` and `'Page'` do nothing. Only marks with data show one, not shapes and buttons |
| Bookmarks | `explorationState` with filters `byName`, the slicer's filter under `objects.merge`, `orderBy` | In files. charted's, with only the visuals that have a state, is a Guess |
| Synced slicers, interactions, open rows of a matrix | `syncGroup`, `visualInteractions`, `expansionStates` | In files. `drillState` is refused |
| Theme | `customTheme.name`, the resource's `name` and `path` all the file's name with `.json` | Drawn. Without the ending the theme is dropped in silence |
| Base theme | `themeCollection.baseTheme` by name, listed in the `SharedResources` package, without the file (Drawn, from a template). `CY24SU10` for a report made here, its own for one from Power BI | In files: all ten in this format name one. Microsoft's six 2026 samples without the file name a newer one, and the public projects that name `CY24SU10` carry it |
| Report settings | `useStylableVisualContainerHeader`, `defaultDrillFilterOtherVisuals`, `useEnhancedTooltips`, in a report with visuals | In files, Drawn |
| Dark filter pane | In the theme: `page` → `outspacePane` and `filterCard` | In files: Power BI's own *Soft Dark*. Per page it was Drawn |
| Text of table rows | In the theme: `fontColorPrimary` and `fontColorSecondary` | Drawn on a visual, where leaving out the second made every other row dark on dark. In the theme, Schema |
| Page background and wallpaper | `background`, `outspace`, each with `transparency` | In files, Drawn |
| Titles, backgrounds, borders | `visualContainerObjects` | In files, Drawn. `title.italic` and `subTitle.fontFamily` are Schema |
| Axes | `categoryAxis` and `valueAxis`, on scatter charts too | In files, Drawn. On scatter charts `end`, units and decimals of the x-axis are Schema |
| Second axis | `valueAxis.sec…` | In files: showing it, its title, range and text size. Its colours, fonts, units, decimals and title text are Schema |
| Colour of columns and bars | `dataPoint.fill` without a selector | In files, Drawn |
| Colour of a line | `dataPoint.fill` with the measure in `selector.metadata` | In files, Drawn. Without the selector a line keeps the theme's colour |
| Colour of a series or a point | `dataPoint.fill` with a `scopeId` comparison | In files, Drawn |
| How see-through an area is | `dataPoint.transparency` | Drawn. `plotArea` and `shapes` do nothing |
| Lines | `lineStyles` | In files. `'smooth'` and the width Drawn |
| Data labels, legend | `labels`, `legend` | In files, Drawn. Never seen: `'InsideCenter'`, `'BottomRight'`, `'TopRight'`, `'outside'` |
| Constant line | `y1AxisReferenceLine`, `selector.id` `"1"` | In files, Drawn, on lying bars too, where it stands upright. On stacked bars: Schema |
| Average, min and max lines | `referenceLine`, with the measure's `SelectRef` | In files. `style` there is Schema |
| Trend line | `trend.show` | In files |
| Tables: columns, data bars | `columnWidth`, `columnFormatting` by `metadata` | In files, Drawn |
| Tables and matrices as wide as their visual | `columnHeaders.columnAdjustment` `'growToFit'` | Drawn, for both: the columns share what is left. Schema |
| What is behind a table's rows | `values.backColorPrimary` and `backColorSecondary`, `columnHeaders`, `total` and `rowHeaders` `.backColor`; the page's colour as `ThemeDataColor` 0 | Drawn |
| The order of a pie | `sortDefinition` by the measure, where charted has no order set | In files, Drawn: the colours follow it. By name when it isn't said |
| Decimals of a pie's percents | `labels.percentageLabelPrecision` | Drawn. Two when it isn't said |
| Round corners | `border.radius`, in the theme | In files on visuals, Drawn from the theme. It takes room inside: see below |
| Padding | `visualContainerObjects.padding`, `top` and `bottom` | Drawn: `0D` takes away 5 pixels at each |
| Tables: colours by value | `FillRule` or `Conditional` under a `dataViewWildcard`, with `nullColoringStrategy` | In files. The gradient of two colours Drawn |
| Matrix totals | `subTotals`, `rowTotal`, `columnTotal`; subtotals of rows by `id` `Row` | In files |
| Cards | `labels`, `categoryLabels`; multi-row: `dataLabels`, `card` | In files, Drawn |
| Gauge, KPI | `axis`, `calloutValue`, `dataPoint.target`; `indicator`, `status`, `goals` | In files. `goals.direction` and `goals.showGoal` are Schema |
| Waterfall | `sentimentColors` | In files, Drawn. `breakdown.maxBreakdowns` is Schema |
| Slicers | `data.mode`, `general.orientation`, `selection`, `header`, `items` | In files, Drawn. `header.background` and `relativeRange`, `relativeDuration`, `relativePeriod` are Schema |
| Buttons | `show` in an entry without a selector; colours, text and icon in one with `id` `default`, `hover` or `selected` | In files |
| A button's link | `visualLink` with `show: true` | In files, Drawn. Without `show` it does nothing |
| No tooltip on a button | `visualLink.showDefaultTooltip: false` | In files, Drawn. `suppressDefaultTooltip` does nothing |
| Page navigator | `fill` by state, `layout.orientation`, `pages.showHiddenPages` | In files |
| Shapes | `shape.tileShape` and `roundEdge` without a selector, colours by `default` | In files. `'oval'` and `'rectangleRounded'` are Schema |
| Pictures | `general.imageUrl`, a registered resource; `imageScaling` | In files, Drawn. `'Fit'` (stretch) is Schema |
| A map | `azureMap`: `Category`, `Size`, or `Tooltips` for the value of a filled one; `filledMap.show` and `bubbleLayer.show`; a filled one's colours a `linearGradient2` in `dataPoint.fill`, for every point | In files: 51 maps in Microsoft's samples, four of them `azureMap` in the samples of 2026. `minColor` and `maxColor` for the theme's own colours are in its filled maps, not seen in an `azureMap`. Not opened in Power BI yet |
| A map's coordinates | `Y` for the latitude and `X` for the longitude, columns that aren't summarised | In none of Microsoft's files. 45 of 54 `azureMap` visuals with coordinates in public projects on GitHub have them so. Not opened in Power BI yet |
| A picture from a measure | `image.sourceType` `'imageData'` with `image.sourceField`, a `Measure` or `Aggregation`, and no `query` | Schema. Microsoft's page on the image visual says it can be bound to the model, and a public guide (data-goblin's power-bi-agentic-development) names the same two. Not opened in Power BI yet |
| Text boxes | `general.paragraphs` | In files, Drawn |

## Seen in Power BI Desktop, 26 and 27 December 2026

Six templates (`charted export pbit`) opened with their rows: Harbor & Pine, Corner Shop and four
of the gallery. Pages, colours, text sizes, titles, slicers, data bars, colours by a rule and the
waterfall chart are close to charted's drawing. What differed, and what an export does since. All
six were opened again on 27 December with the second column in them, and it does what it says.
The round corners brought a fault of their own, told under the table; what an export does about
it now is made of remedies that were seen to work, and wasn't itself seen when this was written.

| Seen | An export now |
|---|---|
| **A bar under a table whose columns add up to about its width.** It covered the only row of a headline table, and brought a second bar beside it. The columns have the width said. Round them the visual keeps 11 pixels (5 and 6), and 10 more for the bar beside rows: 582 pixels of columns in a visual of 592 had the bar, 542 in 560 hadn't | makes the columns narrower, all alike, until they fit in the visual less 22 pixels. Not when they are more than a tenth wider than the visual: that is scrolled in charted too |
| **Rows tinted on a table that has no background.** The theme gave all tables' rows the colour of a visual's background. Headers and a table's total had the page's colour, which showed on tables that do have one | gives rows, headers and total what is behind the table: its background, a shape or a visual under it, or the page |
| **Two rows for five small charts side by side**, the second empty | says the rows too, when it can look at the data |
| **Tables without widths as narrow as their text** | says `growToFit` |
| **`$620K` on a card for `$620.3K`**; labels `$135K` for `$134.7K` | says one decimal where the number is shortened |
| **`$0.30M` and an axis in `$0.3M` for `$302.6K` and `$300K`** | says thousands there |
| **A donut by name**, and coloured in that order; percents with two decimals | sorts by value, one decimal |
| Square corners | says charted's 12 pixels in the theme |
| **Names of months at an angle** where charted leaves every other one out | nothing: no setting found for it |
| **The total of a table that scrolls stays in sight.** charted's is under the last row, and scrolls with it | nothing: Power BI has no such choice |

**A round border takes room.** Four headline tables of 299 by 92, with columns of 276 together, had
both scroll bars as soon as their corners were round. Measured from the side of the visual to its
table: 6 pixels with a square border, 8 with a radius of 4, 10 with 12. That is the padding of 5,
the line of 1, and about 0.3 of the radius, at every side (`drawn::inset`). Tried on them:

| Tried | Bars |
|---|---|
| Columns of 263 together | Upright only |
| `padding` 0 at all four sides | None, but the text is 7 pixels from the edge |
| Both | None |
| A radius of 4 | Both |

So an export takes the border off the room for the columns too, and writes a `padding` of 0 at the
top and bottom of a table whose rows fit only so (`drawn::tight`). The sides keep theirs, as here,
and so does a table with room, or with more rows than would fit anyway. How high a table is, in
pixels: a line of text is 1.33 of its size; a row is a line, twice the row padding and 1; the
headers the same and 8 more. By that these tables need 78 pixels; 72 were left, and 82 are without
the padding. No visual without a border is touched.

**Units and decimals, and data that changes.** What an export says of these follows from the
numbers it finds, and stays when they change (`pbir/seen.rs`). So the unit is left to Power BI
where it chooses charted's: on cards, and on charts between ten and a hundred thousand and above a
million. It is said for the largest number between 100,000 and a million (thousands) and the same
under a thousand million, where Power BI takes the next unit at a tenth of it. When such data
grows tenfold the chart reads `$3,026.0K`: clumsy, not wrong. Labels under ten thousand are said
to have no unit, as here. One decimal is right for a number of any size with a unit, but one that
falls under ten thousand on a card shows it too (`$9,876.0`). Nothing is said where a setting was
made, or where a chart's fields need different ones. An export without the data (its files are
gone) says none of it.

## The base theme

`CY24SU10` is Power BI's own of October 2024. It is what Fabric's command line gives a blank
report, with the same `reportVersionAtImport`, `"5.61"`; schema 2.1.0 wants a text there. Every
Desktop that reads this format is newer, so none lacks it. The base themes seen after it are
`CY26SU05` and `Fluent2-CY26SU04`, `08` and `11`. An older Desktop hasn't got those, what it does
then isn't known, and Fluent 2 brings borders with round corners, padding, smooth lines and
legends at the bottom, which charted doesn't draw.

What `CY24SU10` says and charted draws otherwise, each visual says or the report's theme does
(`drawn::themed`): text sizes, axis titles, gridlines, the colours and font of each class of text,
one line for a title, no name before a legend, no lines between small charts, the space around the
page. What stays the base theme's: the padding of a slicer's values, and how see-through a KPI's
trend is.

## Traps

- **A button's fill or outline that does nothing.** `show` inside the entry of a state isn't
  read. In reports that had it there, no fill was ever painted, and an outline that was off
  still showed. All of the about 2,000 filled buttons in Microsoft's samples say it in an
  entry of its own. charted does too.
- **A text box scrolls** when it is lower than its text and 10 pixels: a line is 4/3 of the
  text's size in pixels, 17 at the least (measured in the Service). charted's own boxes keep
  more room than that, so one that shows its text whole here does so there. The export report
  names those that don't (`text::least_height`), without counting where long lines wrap.
- **`FORMAT` without a locale** writes numbers by the model's culture. An export says `en-US`,
  which is what charted's own FORMAT does without one, so the two agree and the report says
  nothing. Note it again if an export ever gets another culture: text that something reads,
  such as the coordinates of a drawn picture, breaks with a decimal comma.
- **Colours only the theme says can come late.** Opened for the first time in a browser set to
  dark, the Service drew the values of a slicer without them until the page was loaded again.
  charted leaves colours to the theme on purpose, so that another can be picked.
- **Import: words for colours.** Power BI writes `'minColor'`, `'maxColor'`, `'foreground'` and
  the like as literals until someone picks a colour, and in most data bars.

## What only a look in Power BI can settle

1. That tables in a round border have no bars any more: the last paragraphs above.
2. The Schema and Guess rows above, the second axis first.
3. That a dark theme's filter pane and tables take their colours from the theme: the six pages
   were light.
4. A slicer with *the last n months* chosen: that its boxes show it.
5. A bookmark: that applying one leaves alone what it doesn't mention.
