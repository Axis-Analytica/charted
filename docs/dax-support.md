<!-- Generated from crates/dax/src/catalog.rs; run `CHARTED_UPDATE_DOCS=1 cargo test -p charted-dax` to refresh. -->
# DAX support

charted evaluates DAX by compiling each visual's measures to one SQL query for DuckDB. Every function below is checked against a reference interpreter on a fixture model (golden tests plus thousands of randomly generated measures).

## Evaluated (226 functions)

### Aggregation

| Function | Description |
|---|---|
| `APPROXIMATEDISTINCTCOUNT ( Column )` | The number of distinct values in a column, not counting blank (exact in charted). |
| `AVERAGE ( Column )` | The arithmetic mean of a column's numbers. |
| `AVERAGEA ( Column )` | The mean of a column, counting text as zero. |
| `AVERAGEX ( Table, Expression )` | The mean of an expression evaluated for each row of a table. |
| `COUNT ( Column )` | The number of non-blank values in a column. |
| `COUNTA ( Column )` | The number of non-blank values in a column. |
| `COUNTAX ( Table, Expression )` | The number of rows where an expression is not blank. |
| `COUNTBLANK ( Column )` | The number of blank values in a column. |
| `COUNTROWS ( [Table] )` | How many rows a table has under the filters in place. |
| `COUNTX ( Table, Expression )` | The number of rows for which an expression is not blank. |
| `DISTINCTCOUNT ( Column )` | How many different values a column has. Blank is one of them. |
| `DISTINCTCOUNTNOBLANK ( Column )` | How many different values a column has, leaving blank out. |
| `MAX ( ColumnOrValue, [Value2] )` | The largest value in a column, or the larger of two values. |
| `MAXA ( Column )` | The largest value, counting logical values. |
| `MAXX ( Table, Expression )` | The largest value of an expression evaluated for each row. |
| `MEDIAN ( Column )` | The median of a column's numbers. |
| `MEDIANX ( Table, Expression )` | The median of an expression evaluated for each row. |
| `MIN ( ColumnOrValue, [Value2] )` | The smallest value in a column, or the smaller of two values. |
| `MINA ( Column )` | The smallest value, counting logical values. |
| `MINX ( Table, Expression )` | The smallest value of an expression evaluated for each row. |
| `PERCENTILE.EXC ( Column, K )` | The k-th percentile, exclusive: k must leave a value on each side. |
| `PERCENTILE.INC ( Column, K )` | The k-th percentile, inclusive. |
| `PERCENTILEX.EXC ( Table, Expression, K )` | The k-th percentile of an expression evaluated for each row, exclusive. |
| `PERCENTILEX.INC ( Table, Expression, K )` | The k-th percentile of an expression evaluated for each row, inclusive. |
| `PRODUCT ( Column )` | The product of a column's numbers. |
| `PRODUCTX ( Table, Expression )` | The product of an expression evaluated for each row. |
| `SUM ( Column )` | The sum of a column's numbers. |
| `SUMX ( Table, Expression )` | Works the expression out for each row of a table and adds up the results. |

### Bitwise

| Function | Description |
|---|---|
| `BITAND ( Number1, Number2 )` | The bitwise AND of two whole numbers. |
| `BITLSHIFT ( Number, ShiftAmount )` | A whole number shifted left by a number of bits. |
| `BITOR ( Number1, Number2 )` | The bitwise OR of two whole numbers. |
| `BITRSHIFT ( Number, ShiftAmount )` | A whole number shifted right by a number of bits. |
| `BITXOR ( Number1, Number2 )` | The bitwise exclusive OR of two whole numbers. |

### Date and time

| Function | Description |
|---|---|
| `DATE ( Year, Month, Day )` | A date from its parts. |
| `DATEDIFF ( Date1, Date2, Interval )` | The number of interval boundaries between two dates. |
| `DATEVALUE ( DateText )` | Converts text to a date. |
| `DAY ( Date )` | The day of the month. |
| `EDATE ( StartDate, Months )` | The date a number of months before or after. |
| `EOMONTH ( StartDate, Months )` | The last day of the month a number of months away. |
| `HOUR ( DateTime )` | The hour of a time. |
| `MINUTE ( DateTime )` | The minute of a time. |
| `MONTH ( Date )` | The month, 1 to 12. |
| `NETWORKDAYS ( StartDate, EndDate, [Weekend] )` | The number of working days between two dates, both included (charted doesn't take a holidays table yet). |
| `NOW (  )` | The current date and time. |
| `QUARTER ( Date )` | The quarter, 1 to 4. |
| `SECOND ( DateTime )` | The seconds of a time, 0 to 59. |
| `TIME ( Hour, Minute, Second )` | A time from hours, minutes and seconds (hours past 24 wrap round). |
| `TIMEVALUE ( TimeText )` | A time from text such as 15:45 or 3:45 PM. |
| `TODAY (  )` | The current date. |
| `UTCNOW (  )` | The current date and time in UTC. |
| `UTCTODAY (  )` | The current date in UTC. |
| `WEEKDAY ( Date, [ReturnType] )` | The day of the week. |
| `WEEKNUM ( Date, [ReturnType] )` | Which week of its year a date is in. Unless ReturnType says otherwise, 1 January is in week 1 and weeks start on Sunday. |
| `YEAR ( Date )` | The year of a date. |
| `YEARFRAC ( StartDate, EndDate, [Basis] )` | The fraction of a year between two dates. |

### Filter

| Function | Description |
|---|---|
| `ALL ( [TableOrColumn], [Column]… )` | Removes filters from a table or columns. As a table, returns all rows or distinct values ignoring filters. |
| `ALLEXCEPT ( Table, Column, [Column]… )` | Removes all filters on a table except those on the listed columns. |
| `ALLSELECTED ( [TableOrColumn], [Column]… )` | Removes filters from inside the visual, keeping the filters from outside it (slicers, page and report filters). |
| `CALCULATE ( Expression, [Filter]… )` | Evaluates an expression in a filter context changed by the filters. |
| `CALCULATETABLE ( Table, [Filter]… )` | Evaluates a table in a filter context changed by the filters. |
| `EARLIER ( Column, [Number] )` | A column's value in an outer row context. |
| `FILTER ( Table, Filter )` | The rows of a table for which the expression is TRUE. |
| `FIRSTNONBLANK ( Column, Expression )` | Going up through a column's values, the first where the expression isn't blank. |
| `KEEPFILTERS ( Filter )` | Applies a CALCULATE filter on top of existing filters instead of replacing them. |
| `LASTNONBLANK ( Column, Expression )` | Going up through a column's values, the last where the expression isn't blank. |
| `REMOVEFILTERS ( [TableOrColumn], [Column]… )` | Removes filters from tables or columns (in CALCULATE). |
| `TREATAS ( Table, Column… )` | Applies the rows of a table as filters on unrelated columns. |

### Information

| Function | Description |
|---|---|
| `BLANK (  )` | No value at all, like an empty cell. |
| `ERROR ( ErrorText )` | Raises an error with the given message. |
| `HASONEVALUE ( Column )` | TRUE when the filter context leaves exactly one value of the column. |
| `ISAFTER ( Value1, Value2, [Order], [Value1, Value2, [Order]]… )` | Whether the first values come after the second ones in the given order. |
| `ISBLANK ( Value )` | TRUE when the value is blank. |
| `ISCROSSFILTERED ( TableOrColumn )` | TRUE when the column's table, or a table that filters it, is filtered. |
| `ISEMPTY ( Table )` | Whether a table has no rows. |
| `ISERROR ( Value )` | TRUE when the value is an error. |
| `ISEVEN ( Number )` | Whether a number, rounded, is even. |
| `ISFILTERED ( TableOrColumn )` | TRUE when the column (or any column of the table) is filtered directly. |
| `ISINSCOPE ( Column )` | TRUE when the column is a grouping level of the current row in the visual. |
| `ISLOGICAL ( Value )` | Whether a value is TRUE or FALSE. |
| `ISNONTEXT ( Value )` | Whether a value isn't text (blank isn't text). |
| `ISNUMBER ( Value )` | Whether a value is a number (dates count as numbers). |
| `ISODD ( Number )` | Whether a number, rounded, is odd. |
| `ISONORAFTER ( Value1, Value2, [Order], [Value1, Value2, [Order]]… )` | Whether the first values come after the second ones in the given order, or are the same. |
| `ISSELECTEDMEASURE ( Measure, [Measure]… )` | In a calculation item, TRUE when the item is applied to one of these measures. |
| `ISTEXT ( Value )` | Whether a value is text. |
| `LOOKUPVALUE ( ResultColumn, SearchColumn, SearchValue, [SearchColumn, SearchValue]…, [AlternateResult] )` | The value of a column in the row matching the search values. |
| `NAMEOF ( Value )` | The name of a column or measure, as 'Table'[Name] (field parameters use it). |
| `SELECTEDMEASURE (  )` | In a calculation item, the measure the item is applied to. |
| `SELECTEDMEASUREFORMATSTRING (  )` | In a calculation item, the format string of the measure the item is applied to. |
| `SELECTEDMEASURENAME (  )` | In a calculation item, the name of the measure the item is applied to. |
| `SELECTEDVALUE ( Column, [AlternateResult] )` | The column's value when the filter context leaves exactly one, otherwise the alternate result. |
| `USERCULTURE (  )` | The language of the person who looks at the report: always en-US in charted. |

### Logical

| Function | Description |
|---|---|
| `AND ( Logical1, Logical2 )` | TRUE when both arguments are TRUE. |
| `COALESCE ( Value1, Value2, [Value]… )` | The first argument that is not blank. |
| `FALSE (  )` | FALSE, written as a function. |
| `IF ( LogicalTest, ValueIfTrue, [ValueIfFalse] )` | Returns one value when a condition is TRUE and another when it is FALSE. |
| `IFERROR ( Value, ValueIfError )` | The value, or another when it is an error. |
| `NOT ( Logical )` | Reverses TRUE and FALSE. |
| `OR ( Logical1, Logical2 )` | TRUE when either argument is TRUE. |
| `SWITCH ( Expression, Value, Result, [Value, Result]…, [Else] )` | Returns the result for the first value that matches the expression. |
| `TRUE (  )` | TRUE, written as a function. |

### Math

| Function | Description |
|---|---|
| `ABS ( Number )` | How far a number is from zero: ABS ( -3 ) is 3. |
| `ACOS ( Number )` | The arccosine of a number, in radians. |
| `ACOSH ( Number )` | The number, 0 or more, that COSH turns into this one (1 or more). |
| `ACOT ( Number )` | The arccotangent of a number, in radians. |
| `ACOTH ( Number )` | The number that COTH turns into this one (below -1 or above 1). |
| `ASIN ( Number )` | The arcsine of a number, in radians. |
| `ASINH ( Number )` | The number that SINH turns into this one. |
| `ATAN ( Number )` | The arctangent of a number, in radians. |
| `ATANH ( Number )` | The number that TANH turns into this one (between -1 and 1). |
| `CEILING ( Number, Significance )` | Rounds up to the nearest multiple of significance. |
| `COS ( Number )` | The cosine of an angle in radians. |
| `COSH ( Number )` | The hyperbolic cosine: halfway between e^x and e^-x. |
| `COT ( Number )` | COS divided by SIN of an angle in radians. |
| `COTH ( Number )` | The hyperbolic cotangent of a number. |
| `DEGREES ( Angle )` | An angle in degrees, from one in radians: π gives 180. |
| `DIVIDE ( Numerator, Denominator, [AlternateResult] )` | Divides, returning the alternate result (blank by default) when the denominator is zero. |
| `EVEN ( Number )` | Rounds a number away from zero to the nearest even integer. |
| `EXP ( Number )` | e raised to a power. |
| `FACT ( Number )` | The factorial of a number. |
| `FLOOR ( Number, Significance )` | Down to a multiple of the significance: FLOOR ( 7, 5 ) is 5. |
| `GCD ( Number1, Number2 )` | The largest whole number that divides both. |
| `INT ( Number )` | Rounds down to an integer. |
| `ISO.CEILING ( Number, [Significance] )` | Rounds a number up to the nearest multiple of significance, whatever the signs. |
| `LCM ( Number1, Number2 )` | The smallest whole number that both divide. |
| `LN ( Number )` | The natural logarithm. |
| `LOG ( Number, [Base] )` | The logarithm in a base (10 by default). |
| `LOG10 ( Number )` | Which power of 10 a number is: LOG10 ( 1000 ) is 3. |
| `MOD ( Number, Divisor )` | The remainder after division. |
| `MROUND ( Number, Multiple )` | Rounds a number to the nearest multiple. |
| `ODD ( Number )` | Rounds a number away from zero to the nearest odd integer. |
| `PI (  )` | The number π, 3.14159265358979. |
| `POWER ( Number, Power )` | One number to the power of another: POWER ( 2, 3 ) is 8. |
| `QUOTIENT ( Numerator, Denominator )` | How many whole times the denominator goes into the numerator: QUOTIENT ( 7, 2 ) is 3. |
| `RADIANS ( Angle )` | An angle in radians, from one in degrees: 180 gives π. |
| `RAND (  )` | A random number from 0 up to 1. |
| `RANDBETWEEN ( Bottom, Top )` | A random integer between two numbers. |
| `ROUND ( Number, NumDigits )` | To a number of decimals, with halves away from zero. A negative number of digits rounds to tens, hundreds and so on. |
| `ROUNDDOWN ( Number, NumDigits )` | Rounds towards zero. |
| `ROUNDUP ( Number, NumDigits )` | Rounds away from zero. |
| `SIGN ( Number )` | 1, 0 or -1 for the sign of a number. |
| `SIN ( Number )` | The sine of an angle in radians. |
| `SINH ( Number )` | The hyperbolic sine: half of e^x less e^-x. |
| `SQRT ( Number )` | The square root. |
| `SQRTPI ( Number )` | Multiplies by π, then takes the square root. |
| `TAN ( Number )` | The tangent of an angle in radians. |
| `TANH ( Number )` | SINH divided by COSH, always between -1 and 1. |
| `TRUNC ( Number, [NumDigits] )` | Truncates to an integer or digits. |

### Other

| Function | Description |
|---|---|
| `CURRENCY ( Value )` | The value as a currency: rounded to 4 decimals. |

### Parent and child

| Function | Description |
|---|---|
| `PATH ( ID_ColumnName, Parent_ColumnName )` | The ids from the top of a parent-child hierarchy down to the current row's, joined by vertical bars (in a calculated column). |
| `PATHCONTAINS ( Path, Item )` | TRUE when an item is one of a path's ids. |
| `PATHITEM ( Path, Position, [Type] )` | The id at a position of a path, counting from the top; Type INTEGER returns it as a number. |
| `PATHITEMREVERSE ( Path, Position, [Type] )` | The id at a position of a path, counting from the end. |
| `PATHLENGTH ( Path )` | How many ids a path has. |

### Relationships

| Function | Description |
|---|---|
| `RELATED ( Column )` | The value of a column in the related table on the one side of a relationship. |
| `RELATEDTABLE ( Table )` | The rows of a table on the many side related to the current row. |
| `USERELATIONSHIP ( ColumnName1, ColumnName2 )` | Uses an inactive relationship for the duration of a CALCULATE. |

### Statistical

| Function | Description |
|---|---|
| `GEOMEAN ( Column )` | The geometric mean of a column's numbers. |
| `GEOMEANX ( Table, Expression )` | The geometric mean of an expression evaluated for each row. |
| `RANKX ( Table, Expression, [Value], [Order], [Ties] )` | The rank of a value among the values of an expression over a table. |
| `STDEV.P ( Column )` | The standard deviation of a population. |
| `STDEV.S ( Column )` | The standard deviation of a sample. |
| `STDEVX.P ( Table, Expression )` | The standard deviation of a population, from an expression per row. |
| `STDEVX.S ( Table, Expression )` | The standard deviation of a sample, from an expression per row. |
| `VAR.P ( Column )` | The variance of a population. |
| `VAR.S ( Column )` | The variance of a sample. |
| `VARX.P ( Table, Expression )` | The variance of a population, from an expression per row. |
| `VARX.S ( Table, Expression )` | The variance of a sample, from an expression per row. |

### Table

| Function | Description |
|---|---|
| `ADDCOLUMNS ( Table, Name, Expression, [Name, Expression]… )` | Adds calculated columns to a table. |
| `CALENDAR ( StartDate, EndDate )` | A table with one column, Date, of every date from the start date to the end date. |
| `CONTAINS ( Table, Column, Value, [Column, Value]… )` | Whether a table has a row with these values. |
| `CROSSJOIN ( Table1, Table2, [Table3…] )` | Every row of one table with every row of the others. |
| `DATATABLE ( ColumnName, DataType, [ColumnName, DataType…], Data )` | A table written out as constants: { { value, … }, … }. |
| `DISTINCT ( ColumnOrTable )` | The distinct values of a column (without the blank row), or the distinct rows of a table. |
| `GENERATE ( Table1, Table2 )` | The cross join of each row of Table1 with Table2 evaluated in its context. |
| `GENERATESERIES ( StartValue, EndValue, [IncrementValue] )` | A table with one column, Value, of the numbers from the start value to the end value. |
| `ROW ( Name, Expression, [Name, Expression…] )` | A table of one row. |
| `SELECTCOLUMNS ( Table, Name, Expression, [Name, Expression]… )` | A table with the given columns. |
| `SUMMARIZE ( Table, GroupByColumn…, [Name, Expression]… )` | A table grouped by columns, with optional expressions. |
| `SUMMARIZECOLUMNS ( GroupByColumn…, [Filter]…, [Name, Expression]… )` | A table grouped by columns with expressions, as visuals use. |
| `TOPN ( N, Table, [OrderBy], [Order]… )` | The top N rows of a table by an expression. |
| `VALUES ( TableOrColumn )` | The distinct values of a column (with the blank row when unmatched rows exist), or a table's rows. |

### Text

| Function | Description |
|---|---|
| `COMBINEVALUES ( Delimiter, Expression, Expression, [Expression]… )` | Joins two or more texts with a delimiter. |
| `CONCATENATE ( Text1, Text2 )` | Joins two text strings. |
| `CONCATENATEX ( Table, Expression, [Delimiter], [OrderBy], [Order] )` | Joins an expression evaluated for each row. |
| `CONTAINSSTRING ( WithinText, FindText )` | Whether text contains other text, ignoring case; ? and * are wildcards. |
| `CONTAINSSTRINGEXACT ( WithinText, FindText )` | Whether text contains other text, matching case. |
| `EXACT ( Text1, Text2 )` | Whether two texts are the same, matching case. |
| `FIND ( FindText, WithinText, [StartNum], [NotFoundValue] )` | The position of text within text (case-sensitive). |
| `FIXED ( Number, [Decimals], [NoCommas] )` | A number rounded to a number of decimals, as text with thousands separators. |
| `FORMAT ( Value, FormatString, [LocaleName] )` | Converts a value to text with a format string. |
| `LEFT ( Text, [NumChars] )` | Characters from the start of text. |
| `LEN ( Text )` | The number of characters. |
| `LOWER ( Text )` | Text in lower case. |
| `MID ( Text, StartNum, NumChars )` | Characters from the middle of text. |
| `REPLACE ( OldText, StartNum, NumChars, NewText )` | Replaces part of text by position. |
| `REPT ( Text, NumberTimes )` | Text repeated a number of times. |
| `RIGHT ( Text, [NumChars] )` | Characters from the end of text. |
| `SEARCH ( FindText, WithinText, [StartNum], [NotFoundValue] )` | The position of text within text (not case-sensitive). |
| `SUBSTITUTE ( Text, OldText, NewText, [InstanceNum] )` | Replaces text by matching. |
| `TRIM ( Text )` | Removes spaces from both ends and repeated spaces between words. |
| `UNICHAR ( Number )` | The character with a Unicode number. |
| `UNICODE ( Text )` | The Unicode number of the first character of text. |
| `UPPER ( Text )` | Text in upper case. |
| `VALUE ( Text )` | Converts text to a number. |

### Time intelligence

| Function | Description |
|---|---|
| `DATEADD ( Dates, NumberOfIntervals, Interval )` | Dates shifted by a number of intervals. |
| `DATESBETWEEN ( Dates, StartDate, EndDate )` | The dates of a date column from one day to another, both included. |
| `DATESINPERIOD ( Dates, StartDate, NumberOfIntervals, Interval )` | Dates in a period starting at a date (ending at it when the number is negative). |
| `DATESMTD ( Dates )` | Dates from the start of the month to the last date in context. |
| `DATESQTD ( Dates )` | Dates from the start of the quarter to the last date in context. |
| `DATESYTD ( Dates, [YearEndDate] )` | Dates from the start of the year to the last date in context. |
| `FIRSTDATE ( Dates )` | The first date in context. |
| `LASTDATE ( Dates )` | The last date in context. |
| `NEXTDAY ( Dates )` | The day after the last date. |
| `NEXTMONTH ( Dates )` | The dates of the next month. |
| `NEXTQUARTER ( Dates )` | The dates of the next quarter. |
| `NEXTYEAR ( Dates )` | The dates of the next year. |
| `PARALLELPERIOD ( Dates, NumberOfIntervals, Interval )` | The whole period a number of intervals away. |
| `PREVIOUSDAY ( Dates )` | The day before the first date. |
| `PREVIOUSMONTH ( Dates )` | The dates of the previous month. |
| `PREVIOUSQUARTER ( Dates )` | The dates of the previous quarter. |
| `PREVIOUSYEAR ( Dates )` | The dates of the previous year. |
| `SAMEPERIODLASTYEAR ( Dates )` | The dates shifted back one year. |
| `TOTALMTD ( Expression, Dates, [Filter] )` | An expression over the month to date. |
| `TOTALQTD ( Expression, Dates, [Filter] )` | An expression over the quarter to date. |
| `TOTALYTD ( Expression, Dates, [Filter], [YearEndDate] )` | An expression over the year to date. |

Also: `VAR … RETURN`, `IN { … }`, arithmetic, comparison, `&&`, `||` and `&` operators, and blank semantics as in Power BI (blank + 1 = 1, blank = 0 is TRUE, DIVIDE by blank is blank).

## Semantics and limits

- **Filter context.** Visual groupings, slicers and page/report filters, CALCULATE filter arguments (Boolean, table, ALL/REMOVEFILTERS/ALLEXCEPT/ALLSELECTED, KEEPFILTERS, VALUES as a filter) and context transition in iterators behave as in Power BI. KEEPFILTERS around an iterated table (`SUMX ( KEEPFILTERS ( ALL ( … ) ), … )`) makes its rows narrow the filters rather than replace them.
- **Automatic dates.** `Sales[Date].[Month]` (Year, Quarter, QuarterNo, Month, MonthNo, Day, Date, by their names in the file's language) reads the hidden date table a Power BI file has for that column, wherever a column can stand. A column without one says so.
- **Relationships.** Active many-to-one and one-to-one relationships filter from the one side to the many side; *Both* also filters the other way. USERELATIONSHIP switches an inactive relationship on inside CALCULATE. Changes that would give filters two active paths between tables are refused, as in Power BI. A many-to-many relationship filters by its keys, from its *to* table to its *from* table or both ways: a row counts once however many rows match it, rows that match none are left out of any filter through it (there is no blank row), and RELATED, SUMMARIZE and ALL of the table don't follow it. Not checked against Power BI yet.
- **Calculated columns** are evaluated per row of their table with no filters, and stored with the data. They may aggregate: `CALCULATE ( SUM ( Sales[Amount] ) )` and measures transition the row into a filter (on every column the row has), `SUM ( Sales[Amount] )` alone is the grand total, RELATEDTABLE, ALLEXCEPT shares, RANKX, EARLIER and variables work as in Power BI. They are recomputed on load, refresh and edits, as set-based SQL (a 20,000-row EARLIER rank takes about 0.3 s).
- **FILTER as a CALCULATE filter** may test measures and values from the outer context, as running totals do: `FILTER ( ALLSELECTED ( 'Date'[Date] ), 'Date'[Date] <= MAX ( 'Date'[Date] ) )`. A filter on the date column of a marked date table (or on a date column that is the key a relationship leads to) replaces every filter on that table, as SQLBI describes it for Power BI (what hasn't been tried there is in [KNOWN-LIMITS.md](KNOWN-LIMITS.md)). As a table, ALLSELECTED returns the rows visible without the visual's own grouping.
- **DATESINPERIOD and DATESBETWEEN** take any date expression for their ends (`MAX ( 'Date'[Date] )`, `EOMONTH ( MAX ( 'Date'[Date] ), -1 )`, `TODAY ()`, a variable), evaluated in the outer filter context; a blank end of DATESBETWEEN is open. **DATEADD** also takes one date, `LASTDATE ( 'Date'[Date] )` or FIRSTDATE, and then any number to shift by. Time-intelligence tables can be iterated (`AVERAGEX ( DATESINPERIOD ( … ), [Sales] )`) as well as used as filters.
- **RANKX** ranks with blank as zero (or empty text), descending by default; ties share a rank and skip the next ones unless DENSE. The value argument may be left out (`RANKX ( T, e, , ASC )`).
- **TOPN** keeps the rows tied at the cut (so it can return more than N). It orders descending by default. A blank order value sorts between zero and the negatives, so it does not tie with zero; RANKX still treats blank as zero. TOPN works as a CALCULATE filter or an iterated table. In one case Power BI adds up all the rows of `SUMX ( TOPN ( … ), … )` instead of the top ones, and charted doesn't (KNOWN-LIMITS.md). **CONCATENATEX** takes its delimiter as text. An order expression sorts the rows (blank as zero or empty text). `VALUES` / `ALL` / `ALLSELECTED` of one text column follow that column's storage order when there is no order expression: a blank stored in the column comes first, then the other values in the order they first appear, and a blank that exists only on the relationship's blank row comes last. With an order expression, up to seven rows keep that order where they tie, and longer lists tie as Power BI's own sort leaves them (checked with up to nine values, descending). Any other source breaks ties by the text.
- **LOOKUPVALUE** finds the rows whose search columns equal the values (evaluated where it is called), ignoring the filter context, and returns the result column's value; several different values are an error unless there is an alternate result. **CALCULATETABLE** and **RELATEDTABLE** read their rows in the changed context and can be iterated or used as filters.
- **FIRSTNONBLANK** and **LASTNONBLANK** test their expression for each visible value of the column, in a row context: a measure or CALCULATE sees that value, a plain `SUM` doesn't. They are a table of one row (a filter, or to iterate) or, where a value is needed, that value. The column's blank value is never the one.
- **ADDCOLUMNS, SELECTCOLUMNS, SUMMARIZE and SUMMARIZECOLUMNS** can be iterated and used as calculated tables; their new columns are named `[Name]` in expressions over them. SUMMARIZE's and SUMMARIZECOLUMNS' new columns are evaluated in each group's filter context; SUMMARIZECOLUMNS crosses the visible values of each table's group columns and leaves out rows whose new columns are all blank. **CALENDAR** and **GENERATESERIES** make a `Date` or `Value` column.
- **TREATAS** works as a CALCULATE filter whose columns are of one table, from a list, from columns of a model table (`VALUES`, `ALL`) or from new columns; values the columns don't have are dropped.
- **PATH** is for calculated columns: a parent that isn't a row heads the path, and a loop is an error, as in Power BI. **PATHITEM** with INTEGER reads the id as a number.
- **Table variables** (`VAR _top = TOPN ( 5, VALUES ( … ), [Sales] )`) are evaluated in the filter context where they are defined and keep those rows wherever they are used: iterated, counted, filtered further, searched with `IN` or TREATAS, or as a CALCULATE filter, inside another CALCULATE or iterator too. Power BI refuses many names for them, `top` and `key` among others: the editor warns, and suggests one it accepts (`_top`).
- **Whole rows of a table as a filter** (`Sales`, `FILTER ( Sales, … )`, `FILTER ( ALL ( Sales ), … )`) filter the tables those rows look up as well, and replace the filters those had, as Power BI's expanded tables do: `CALCULATE ( COUNTROWS ( Product ), Sales )` counts the products sold.
- **A table of one cell** can stand where a value is needed: `VALUES`, `DISTINCT`, `FILTER`, `TOPN`, `CALCULATETABLE`, `SELECTCOLUMNS`, `SUMMARIZE`, `ROW`, `DATEADD`, `SAMEPERIODLASTYEAR`, `PREVIOUSDAY` or `NEXTDAY` with one column, or a variable that holds such a table. No rows give blank, several an error.
- **VAR inside a table expression** (`GENERATE ( …, VAR d = T[Days] RETURN FILTER ( … ) )`) works for values made of the current rows' columns, constants and other variables. One that depends on the filters can be used in the context it was defined in only.
- **IN** takes a list of values or a table expression with as many columns as values.
- **GENERATE** evaluates its second table in the row context of each row of the first, and leaves out rows with nothing in the second. **CROSSJOIN** has every combination of its tables' rows.
- **DATATABLE** takes constants of its column types; dates are written `"2025-01-31"` or `"2025-01-31 10:30:00"`. **ROW** is a table of one row.
- **Filters over several columns**, of one table or more (`FILTER ( Product, … )`, `SUMMARIZE ( Sales, Product[Category], 'Date'[Year] )`), lose only the columns a later filter or row replaces, and keep the values the others have.
- **ISFILTERED** is about filters on the column itself (or any column of the table), **ISCROSSFILTERED** also about those on the rest of its table and on tables that filter it. After context transition every column of the row's table and of the tables it looks up counts as filtered.
- **CALCULATE in a row context** turns the current rows into filters once; its own filters may then replace them, for the measures inside it too (`SUMX ( VALUES ( T[c] ), CALCULATE ( [Sales], ALL ( T[c] ) ) )` adds up the total).
- **Table constructors** `{ 1, 2, 3 }` (a `Value` column) and `{ ( "a", 1 ), ( "b", 2 ) }` (`Value1`, `Value2`…) can be iterated and used as calculated tables; **NAMEOF** gives a column's or measure's name as `'Table'[Name]`. Together they make field parameters.
- **SELECTEDMEASURE, SELECTEDMEASURENAME, SELECTEDMEASUREFORMATSTRING and ISSELECTEDMEASURE** work in calculation items, which apply to the measures a visual shows (not to measures those measures use).
- **FORMAT** follows Power BI's format strings (those of Visual Basic), with one engine behind the SQL and the reference interpreter: the named formats (General Number, Currency, Fixed, Standard, Percent, Scientific, Yes/No, True/False, On/Off, General Date, Long Date, Medium Date, Short Date, Long Time, Medium Time, Short Time), custom number formats (`0 # . , %`, `E+` and `E-`, commas that scale by a thousand, text in quotes or after a backslash, and up to four sections separated by `;`; commas after the decimal point do nothing, and the point is written even with no decimals after it), and custom date and time formats (`d dd ddd dddd ddddd dddddd w ww m mm mmm mmmm q y yy yyyy h hh n nn s ss ttttt c AM/PM am/pm A/P a/p AMPM`; `m` after an hour is minutes, else the month; codes are read without regard to case). The format string and the locale may be computed. A blank value gives empty text, and text passes through unchanged. The third argument takes en-US (the default), en-GB, en-AU, en-NZ, de-DE, fr-FR, es-ES, it-IT, nl-NL, da-DK and pt-BR. en-US is checked against Power BI; of the others only a few formats are (KNOWN-LIMITS.md).
- **IFERROR and ISERROR** catch an error raised by the value's own expression: a failed conversion (VALUE, DATEVALUE), FIND or SEARCH that finds nothing, ERROR, an invalid argument, a number divided by zero, and the same inside measures the expression refers to, or row by row inside an iterator (`SUMX ( t, IFERROR ( … ) )`). An error raised while an iterator or aggregate inside the value reads its rows (`IFERROR ( SUMX ( t, VALUE ( … ) ), 0 )`) is not caught, nor is a percentile out of range, as in Power BI: the visual shows the error, never a wrong value. A date shift over a selection with gaps isn't caught, as in Power BI. Without them, dividing by zero gives Infinity or NaN, not an error. **ERROR** stops the measure with its message.
- **MEDIAN and PERCENTILE** leave out a column's blank values. In MEDIANX and PERCENTILEX blanks count, as the lowest values, also those of a column.
- **Text functions** treat blank as empty text; MIN and MAX of two numbers treat blank as zero unless both are blank.
- A measure that is never blank shows a row only where the visual's tables have data (Power BI shows every combination for some such measures).

## Recognised, not yet evaluated (1)

These parse, autocomplete and show their signatures in the editor; using one in a measure reports that it is not supported yet.

`CROSSFILTER`
