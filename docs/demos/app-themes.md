# Demo: app themes and the sample's Sales overview page

Open the sample (*Explore the sample*) in the app (`bin/dev`) or in a browser against the
dev server. The scripted version is `ui/e2e/appthemes.spec.ts`
(`cd ui && npx playwright test e2e/appthemes.spec.ts`; `CHARTED_SHOTS=<dir>` saves
screenshots). `ui/demo/themes.shots.ts` photographs the page in every theme:

```sh
cd ui && CHROMIUM_PATH=$(command -v chromium) npx playwright test -c demo/themes.config.ts
# writes pine.png … orchid.png and gallery.png to /tmp/charted-themes/shots
# (CHARTED_THEMES_OUT moves them)
```

## The page

The sample opens on **Sales overview**: a header with slicers for Year (on 2025),
Region and Channel; four cards (Total sales, Orders, Gross margin, Average order value),
each with its change on the year before; sales by month against the year before; sales
by category; sales by region; and the six best-selling products. Every number is the
sample's own. *Page 1* after it is blank, to build on.

1. **Pick another year** in the Year slicer: the cards, the "year before" line and the
   table's last column all move, because the measures in *Sales → Compared with last
   year* use `SAMEPERIODLASTYEAR`. Clear the slicer and the comparison covers every
   year at once, which says little: the page is meant to be read one year at a time.
2. **Select a card** and open *Format*: *Change* is the second field (the *Change*
   well in *Build*), with the text after it and whether high is good. *Callout value →
   Alignment* and *Category label → Position* give the label-above, value-at-the-start
   layout. A change too small to show reads as no change (no arrow, no colour).

## Themes

1. **Open the gallery**: the palette button in the report toolbar, the theme name at
   the end of the status bar, or *Themes…* in the command palette (Ctrl+K).
2. **App theme.** Point at *Harbor*: the top bar, rail, panes, status bar, the page and
   its charts all turn, and turn back when the pointer leaves. Click it to keep it.
   The project isn't marked as changed: the theme is yours, kept in charted's state
   folder (`settings.json`), and it is still there after a restart and in every other
   project. *Match system* is Pine in light mode and Evergreen in dark, and follows the
   system as it changes. Under Omarchy there is also *Omarchy*, the default there,
   which follows the desktop theme and Hyprland's rounding as before.
3. **By keyboard.** Tab reaches each group once; the arrow keys move between its cards
   (previewing each), and Enter or Space chooses.
4. **This report.** *Follow the app* is the default. Click *Pine* here, then make the
   app theme *Ember*: charted is Ember and the report stays Pine. A pinned theme is
   saved with the report, undoes like any report change, and goes out in a Power BI
   export as an ordinary theme file (`dataColors`, `background`, `foreground`,
   `foregroundNeutralSecondary`, `backgroundLight`, `backgroundNeutral`, `tableAccent`,
   `good`, `bad`). *Browse for themes…* imports a Power BI theme file, and *Customize
   current theme…* opens the editor on the colours the report is showing.
5. **The agent.** "Make it Pine" or "use the Harbor theme" pins the report
   (`set_theme`); "switch charted to the dark green theme" changes the app
   (`set_app_theme`).

## What is checked

`ui/src/design/appThemes.test.ts` holds every theme to: text and muted text at 4.5:1 on
each surface they sit on, the accent against its on-colour at 4.5:1, the colours for
better and worse at 4.5:1 on the page and its cards, and for the chart palette a
lightness band, a chroma floor, neighbours that stay apart with protanopia and
deuteranopia and in lightness, and 3:1 against the page and its cards.

## Not yet

- Toolbars, the top bar and the panes are restyled, not redesigned.
- A line chart can't dash one series, so "year before" is a second colour.
- Nobody has looked at the themes in the real Mac and Windows web views.
