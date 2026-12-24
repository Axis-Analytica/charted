// What to do next about each line of the import report. The core says why a line is
// there with a code (`SkipCode`, crates/tmdl/src/read.rs); every code has a next step
// here, and the type makes a code without one a compile error.
import type { SkipCode } from "../bridge/generated/SkipCode";
import { msg } from "../i18n";

export const NEXT_STEP: Record<SkipCode, string> = {
  autoDateTable: msg("Make a date table in the Model view, and use its year, quarter and month instead."),
  queryKept: msg("Nothing to do for Power BI: an export has it unchanged. To load newer data here, get the same data from a file or a database in Transform data."),
  partitionsKept: msg("Nothing to do for Power BI: an export has them unchanged. To load newer data here, add a table with the same data in Transform data."),
  dynamicFormat: msg("The measure shows its static format here. Change that format if it reads wrong."),
  hierarchyLevel: msg("Once the column has data, add the level again in the Fields pane."),
  relationshipColumn: msg("Once both columns are in the model, draw the relationship again in the Model view."),
  roleFilterTable: msg("Once the table is in the model, add the filter again under Security."),
  perspective: msg("Nothing to do. charted shows every table; hide the ones you don't need."),
  translation: msg("Nothing to do. Names stay as the model has them."),
  fileOutside: msg("Copy the linked file into the Power BI project's folder, then import again."),
  tooManyFiles: msg("Import a copy of the project without folders that aren't part of it."),
  fileUnreadable: msg("Check that the file opens and no other program has it locked, then import again."),
  dataNotFound: msg("Open Transform data, select the query and point its source at the file."),
  dataFromWeb: msg("Open Transform data and select the query. charted asks before it downloads its web reader."),
  dataLoadFailed: msg("Open Transform data and select the query. The step that fails says why."),
  measureUnsupported: msg("The measure is kept as written and exports unchanged. To see it here, rewrite it with functions charted evaluates."),
  columnUnsupported: msg("The column is kept as written. Rewrite its formula, or compute it in Transform data."),
  roleUnsupported: msg("The role is kept. Rewrite its filter under Security so that View as can apply it."),
  visualType: msg("Add one of charted's visuals in its place on that page."),
  visualFields: msg("Select the visual and put the fields back in the Visualizations pane."),
  filterCondition: msg("Set the filter again in the Filters pane, or choose again in the slicer."),
  bookmarkParts: msg("Look at the bookmark in the Bookmarks pane, and put what it hides on a page of its own if you need that."),
  embeddedData: msg("Open Transform data and give each empty table a file or a database to load from."),
  valuesNotRead: msg("The rest of the table is there. If you need the column, load the table from its source in Transform data."),
  storedDiffers: msg("Nothing to do while Power BI's values are right for you. Edit the formula to have charted compute it."),
  formatting: msg("Set what you miss in the Format pane. An export from here doesn't have these settings."),
  imageNotRead: msg("Select the image and choose the picture from a file."),
  dataPictures: msg("Use the field in a table or a matrix, with the picture itself in its value (data:image/…)."),
  visualShownAs: msg("Check that it reads well, or pick another visual in the Visualizations pane."),
  other: msg("See what comes across from Power BI in the documentation."),
};

/** The codes whose next step starts in Transform data (the report offers to go there). */
export const IN_QUERY_EDITOR: SkipCode[] = ["queryKept", "partitionsKept", "dataNotFound", "dataFromWeb", "dataLoadFailed", "embeddedData"];

/** Codes of what is kept for Power BI rather than lost (listed on their own). */
export const KEPT: SkipCode[] = ["queryKept", "partitionsKept"];
