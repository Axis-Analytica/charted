// What to do next about each line of the import report. The core says why a line is
// there with a code (`SkipCode`, crates/tmdl/src/read.rs); every code has a next step
// here, and the type makes a code without one a compile error.
import type { SkipCode } from "../bridge/generated/SkipCode";
import { msg } from "../i18n";

export const NEXT_STEP: Record<SkipCode, string> = {
  autoDateTable: msg("Nothing to do. If time intelligence needs a date table, make one in the Model view."),
  queryNotUnderstood: msg("Open Transform data and build the query again with charted's steps, then Close & Apply."),
  partitionUnsupported: msg("Get the same data from a file or a database in Transform data."),
  queryDependsOnSkipped: msg("Fix the query it starts from first. This one follows it."),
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
  other: msg("See what comes across from Power BI in the documentation."),
};

/** The codes whose next step starts in Transform data (the report offers to go there). */
export const IN_QUERY_EDITOR: SkipCode[] = ["queryNotUnderstood", "partitionUnsupported", "queryDependsOnSkipped", "dataNotFound", "dataFromWeb", "dataLoadFailed"];
