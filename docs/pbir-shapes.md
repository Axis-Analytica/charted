# The shapes an export writes, and how each is known

For whoever changes the Power BI export (`crates/tmdl/src/pbir.rs`, `pbir/*.rs`). Power BI
takes a wrong property without a word and draws nothing, so what matters is where a shape
was seen. Best evidence first:

- **Drawn**: seen on screen in the Power BI Service, in reports made with another tool.
- **In files**: in files Power BI wrote, not looked at on screen. Mostly the 59 `.pbix` and
  `.pbit` files of Microsoft's `powerbi-desktop-samples` (ten hold PBIR, the rest the older
  format).
- **Schema**: only in Microsoft's PBIR or theme schemas. The name exists; what it does wasn't
  seen.
- **Guess**: nothing says so.

Last gone through 2026-12-25. An export of every setting has 1,559 pairs of a visual type and
a property. Power BI's files have 805 of them on that type, and 449 more on another type. 207
were drawn only, 97 are in the schema only, and one is in a report not surely saved by Power
BI. **No export of charted's has been compared on screen yet**, so *Drawn* is about the shape,
not about charted's page.

## The table

| What | How it is written | Known from |
|---|---|---|
| Visual types and roles | `TYPES` in `pbir.rs`. A scatter chart's *Details* is `Category`, a KPI's trend `TrendLine` | In files. Drawn too, but for `kpi` and `treemap`. `gauge`'s `MinValue` and `MaxValue` weren't seen |
| Small multiples | Role `Rows`, `smallMultiplesLayout.columnCount` | In files, for five types. `layoutType: 'custom'` is Schema: the files have `rowCount` beside `columnCount` and no `layoutType` |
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
| Base theme | `themeCollection.baseTheme` by name, listed in the `SharedResources` package, without the file. `CY24SU10` for a report made here, its own for one from Power BI | In files: all ten in this format name one. Microsoft's six 2026 samples without the file name a newer one, so `CY24SU10` without its file is a Guess: the public projects that name it carry it |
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
| Text boxes | `general.paragraphs` | In files, Drawn |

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

1. A page as a whole: charted's sizes beside Power BI's, and that naming a base theme without its
   file is enough in a project.
2. The Schema and Guess rows above, the second axis and small multiples first.
3. That a dark theme's filter pane and tables take their colours from the theme.
4. A slicer with *the last n months* chosen: that its boxes show it.
5. A bookmark: that applying one leaves alone what it doesn't mention.
