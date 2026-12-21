# JSON columns demo: parse, expand, and split out a table

A CSV (or any source) often carries JSON inside a column: an object per row, or a list of
line items. *Parse JSON* in Transform data turns it into columns and rows, as Power
Query's *Parse → JSON* and expand buttons do. The scripted version is
`ui/e2e/jsoncolumns.spec.ts` (`cd ui && npx playwright test e2e/jsoncolumns.spec.ts`;
`CHARTED_SHOTS=<dir>` saves screenshots); the core's side is
`crates/core/tests/jsoncolumns.rs`.

Save this as `orders.csv` to follow along:

```csv
id,details,items
1,"{""name"":""Ada"",""vip"":true,""joined"":""2024-01-31"",""address"":{""city"":""Oslo""}}","[{""sku"":""A1"",""qty"":2},{""sku"":""B2"",""qty"":1}]"
2,"{""name"":""Bo"",""vip"":false,""joined"":""2023-12-01""}","[{""sku"":""C3"",""qty"":5}]"
3,"{oops","[]"
```

1. **Get the file.** New project (Ctrl+N), *Get data*, *New source → Text/CSV*, pick
   `orders.csv`. `details` and `items` are text columns full of JSON.
2. **Parse the objects.** On `details`, the column menu → *Parse JSON…* (also under
   *Transform*; it is off for columns that aren't text). charted reads the column and
   says what it found: *Read all 3 rows: 2 objects, 0 lists, 0 other values, 1 not JSON,
   0 blank.* Below is every key in the order first seen, ticked, with the type its
   values suggest (`vip` True/False, `joined` Date, `address` marked *Object*), a sample,
   and the new column's name (`details.name`, editable). Hover a key for the share of
   objects that have it. For a big table it reads the first 1,000 rows; *Scan all rows*
   reads the rest, for keys that only turn up late.
3. **OK** adds the step *Expanded JSON*: `details` goes and the ticked fields follow the
   other columns, typed. The row that isn't JSON stays, with blanks; so does a row
   without a key, and a value that doesn't fit its type. `details.address` still holds
   `{"city":"Oslo"}`: run *Parse JSON* on it to expand it in turn.
4. **Edit it later.** The step's gear reopens the dialog with its fields, names and
   types; keys it doesn't take are listed unticked. *Keep the original column* leaves
   `details` in place and adds the fields beside it.
5. **Parse the lists.** *Parse JSON…* on `items` finds lists, and OK adds *Expanded JSON
   to Rows*: one row per item, the other columns repeated, in the file's order and then
   the list's. Order 3's empty list keeps its row, blank (as Power Query's *Expand to new
   rows* does). Run *Parse JSON* again on `items` to turn the items' fields into columns.
6. **Or give the items a table of their own.** Undo that, open *Parse JSON…* on `items`
   again and tick *Extract to a new table*. Tick the fields of the items you want, and
   under *Columns to keep with it* the key that links the tables (`id`). OK makes a
   query named *orders items* that keeps `id` and `items`, expands the lists into rows
   and the items into `items.sku` and `items.qty`; in *orders*, a *Removed Columns* step
   takes `items` out. *Close & Apply* loads both; relate them on `id` in the Model view.
   - The new query starts from the same source and the steps up to the selected one,
     because a reference would read *orders* after `items` has been removed from it.
     Untick *Remove the column from this query* (with the last step selected) and it is
     a reference to *orders* instead (`Source = orders` in M).
7. **See what Power BI gets.** The *M* tab shows each step as a small `let`:
   `Json.Document` on the column, `Table.ExpandRecordColumn` or
   `Table.ExpandListColumn`, the types, and nested values written back as JSON text so
   the next step can parse them. [What comes across](../powerbi.md#json-columns) lists
   the M and the few places the two differ.

Things to try: a column that mixes objects and lists (the dialog says so and offers
nothing; filter the rows first), a column of plain text (*nothing to expand*), keys with
spaces, quotes, dots or slashes (they work: fields are looked up by JSON Pointer, not by
a path that would need escaping), and a JSON *file* source, whose nested values expand
the same way.

The agent can do the same through its Power Query drafts: ask it to "split the items
column into rows and columns"; it adds `expandJsonRows` and `expandJsonColumns` steps
to a draft you apply.
