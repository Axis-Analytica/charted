//! Signatures and short descriptions of the DAX functions charted knows, for the
//! editor (completion, signature help, hover) and docs/dax-support.md.

use serde::Serialize;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FunctionDoc {
    pub name: &'static str,
    /// Parameter names; optional ones are written `[Name]`, repeating ones end in `…`.
    pub params: Vec<&'static str>,
    pub category: &'static str,
    pub description: &'static str,
    /// Whether charted evaluates it (otherwise it parses and is reported as unsupported).
    pub supported: bool,
}

impl FunctionDoc {
    pub fn signature(&self) -> String {
        format!("{} ( {} )", self.name, self.params.join(", "))
    }
}

/// `NAME | params; separated; by semicolons | category | description`. Argument names follow
/// Microsoft's public DAX reference (learn.microsoft.com/dax); the descriptions are charted's own.
const TABLE: &str = "\
ABS|Number|Math|How far a number is from zero: ABS ( -3 ) is 3.
ACOSH|Number|Math|The number, 0 or more, that COSH turns into this one (1 or more).
ACOS|Number|Math|The arccosine of a number, in radians.
ACOTH|Number|Math|The number that COTH turns into this one (below -1 or above 1).
ACOT|Number|Math|The arccotangent of a number, in radians.
ADDCOLUMNS|Table; Name; Expression; [Name; Expression]…|Table|Adds calculated columns to a table.
ALL|[TableOrColumn]; [Column]…|Filter|Removes filters from a table or columns. As a table, returns all rows or distinct values ignoring filters.
ALLEXCEPT|Table; Column; [Column]…|Filter|Removes all filters on a table except those on the listed columns.
ALLSELECTED|[TableOrColumn]; [Column]…|Filter|Removes filters from inside the visual, keeping the filters from outside it (slicers, page and report filters).
AND|Logical1; Logical2|Logical|TRUE when both arguments are TRUE.
APPROXIMATEDISTINCTCOUNT|Column|Aggregation|The number of distinct values in a column, not counting blank (exact in charted).
ASINH|Number|Math|The number that SINH turns into this one.
ASIN|Number|Math|The arcsine of a number, in radians.
ATANH|Number|Math|The number that TANH turns into this one (between -1 and 1).
ATAN|Number|Math|The arctangent of a number, in radians.
AVERAGE|Column|Aggregation|The arithmetic mean of a column's numbers.
AVERAGEA|Column|Aggregation|The mean of a column, counting text as zero.
AVERAGEX|Table; Expression|Aggregation|The mean of an expression evaluated for each row of a table.
BITAND|Number1; Number2|Bitwise|The bitwise AND of two whole numbers.
BITLSHIFT|Number; ShiftAmount|Bitwise|A whole number shifted left by a number of bits.
BITOR|Number1; Number2|Bitwise|The bitwise OR of two whole numbers.
BITRSHIFT|Number; ShiftAmount|Bitwise|A whole number shifted right by a number of bits.
BITXOR|Number1; Number2|Bitwise|The bitwise exclusive OR of two whole numbers.
BLANK||Information|No value at all, like an empty cell.
CALCULATE|Expression; [Filter]…|Filter|Evaluates an expression in a filter context changed by the filters.
CALCULATETABLE|Table; [Filter]…|Filter|Evaluates a table in a filter context changed by the filters.
CALENDAR|StartDate; EndDate|Table|A table with one column, Date, of every date from the start date to the end date.
CEILING|Number; Significance|Math|Rounds up to the nearest multiple of significance.
COALESCE|Value1; Value2; [Value]…|Logical|The first argument that is not blank.
COMBINEVALUES|Delimiter; Expression; Expression; [Expression]…|Text|Joins two or more texts with a delimiter.
CONCATENATE|Text1; Text2|Text|Joins two text strings.
CONCATENATEX|Table; Expression; [Delimiter]; [OrderBy]; [Order]|Text|Joins an expression evaluated for each row.
CONTAINS|Table; Column; Value; [Column; Value]…|Table|Whether a table has a row with these values.
CONTAINSSTRINGEXACT|WithinText; FindText|Text|Whether text contains other text, matching case.
CONTAINSSTRING|WithinText; FindText|Text|Whether text contains other text, ignoring case; ? and * are wildcards.
COSH|Number|Math|The hyperbolic cosine: halfway between e^x and e^-x.
COS|Number|Math|The cosine of an angle in radians.
COTH|Number|Math|The hyperbolic cotangent of a number.
COT|Number|Math|COS divided by SIN of an angle in radians.
COUNT|Column|Aggregation|The number of non-blank values in a column.
COUNTA|Column|Aggregation|The number of non-blank values in a column.
COUNTAX|Table; Expression|Aggregation|The number of rows where an expression is not blank.
COUNTBLANK|Column|Aggregation|The number of blank values in a column.
COUNTROWS|[Table]|Aggregation|How many rows a table has under the filters in place.
COUNTX|Table; Expression|Aggregation|The number of rows for which an expression is not blank.
CROSSFILTER|Column1; Column2; Direction|Relationships|Changes a relationship's cross-filter direction within a CALCULATE.
CURRENCY|Value|Other|The value as a currency: rounded to 4 decimals.
DATE|Year; Month; Day|Date and time|A date from its parts.
DATEADD|Dates; NumberOfIntervals; Interval|Time intelligence|Dates shifted by a number of intervals.
DATEDIFF|Date1; Date2; Interval|Date and time|The number of interval boundaries between two dates.
DATESBETWEEN|Dates; StartDate; EndDate|Time intelligence|The dates of a date column from one day to another, both included.
DATESINPERIOD|Dates; StartDate; NumberOfIntervals; Interval|Time intelligence|Dates in a period starting at a date (ending at it when the number is negative).
DATESMTD|Dates|Time intelligence|Dates from the start of the month to the last date in context.
DATESQTD|Dates|Time intelligence|Dates from the start of the quarter to the last date in context.
DATESYTD|Dates; [YearEndDate]|Time intelligence|Dates from the start of the year to the last date in context.
DATEVALUE|DateText|Date and time|Converts text to a date.
DAY|Date|Date and time|The day of the month.
DEGREES|Angle|Math|An angle in degrees, from one in radians: π gives 180.
DISTINCTCOUNTNOBLANK|Column|Aggregation|How many different values a column has, leaving blank out.
DISTINCT|ColumnOrTable|Table|The distinct values of a column (without the blank row), or the distinct rows of a table.
DISTINCTCOUNT|Column|Aggregation|How many different values a column has. Blank is one of them.
DIVIDE|Numerator; Denominator; [AlternateResult]|Math|Divides, returning the alternate result (blank by default) when the denominator is zero.
EARLIER|Column; [Number]|Filter|A column's value in an outer row context.
EDATE|StartDate; Months|Date and time|The date a number of months before or after.
EOMONTH|StartDate; Months|Date and time|The last day of the month a number of months away.
EVEN|Number|Math|Rounds a number away from zero to the nearest even integer.
ERROR|ErrorText|Information|Raises an error with the given message.
EXACT|Text1; Text2|Text|Whether two texts are the same, matching case.
EXP|Number|Math|e raised to a power.
FACT|Number|Math|The factorial of a number.
FALSE||Logical|FALSE, written as a function.
FILTER|Table; Filter|Filter|The rows of a table for which the expression is TRUE.
FIND|FindText; WithinText; [StartNum]; [NotFoundValue]|Text|The position of text within text (case-sensitive).
FIRSTDATE|Dates|Time intelligence|The first date in context.
FIRSTNONBLANK|Column; Expression|Filter|Going up through a column's values, the first where the expression isn't blank.
FIXED|Number; [Decimals]; [NoCommas]|Text|A number rounded to a number of decimals, as text with thousands separators.
FLOOR|Number; Significance|Math|Down to a multiple of the significance: FLOOR ( 7, 5 ) is 5.
FORMAT|Value; FormatString; [LocaleName]|Text|Converts a value to text with a format string.
GCD|Number1; Number2|Math|The largest whole number that divides both.
CROSSJOIN|Table1; Table2; [Table3…]|Table|Every row of one table with every row of the others.
DATATABLE|ColumnName; DataType; [ColumnName; DataType…]; Data|Table|A table written out as constants: { { value, … }, … }.
GENERATE|Table1; Table2|Table|The cross join of each row of Table1 with Table2 evaluated in its context.
GENERATESERIES|StartValue; EndValue; [IncrementValue]|Table|A table with one column, Value, of the numbers from the start value to the end value.
GEOMEANX|Table; Expression|Statistical|The geometric mean of an expression evaluated for each row.
GEOMEAN|Column|Statistical|The geometric mean of a column's numbers.
HASONEVALUE|Column|Information|TRUE when the filter context leaves exactly one value of the column.
HOUR|DateTime|Date and time|The hour of a time.
IF|LogicalTest; ValueIfTrue; [ValueIfFalse]|Logical|Returns one value when a condition is TRUE and another when it is FALSE.
IFERROR|Value; ValueIfError|Logical|The value, or another when it is an error.
INT|Number|Math|Rounds down to an integer.
ISAFTER|Value1; Value2; [Order]; [Value1; Value2; [Order]]…|Information|Whether the first values come after the second ones in the given order.
ISBLANK|Value|Information|TRUE when the value is blank.
ISEMPTY|Table|Information|Whether a table has no rows.
ISERROR|Value|Information|TRUE when the value is an error.
ISEVEN|Number|Information|Whether a number, rounded, is even.
ISFILTERED|TableOrColumn|Information|TRUE when the column (or any column of the table) is filtered directly.
ISCROSSFILTERED|TableOrColumn|Information|TRUE when the column's table, or a table that filters it, is filtered.
ISINSCOPE|Column|Information|TRUE when the column is a grouping level of the current row in the visual.
ISLOGICAL|Value|Information|Whether a value is TRUE or FALSE.
ISNONTEXT|Value|Information|Whether a value isn't text (blank isn't text).
ISNUMBER|Value|Information|Whether a value is a number (dates count as numbers).
ISO.CEILING|Number; [Significance]|Math|Rounds a number up to the nearest multiple of significance, whatever the signs.
ISODD|Number|Information|Whether a number, rounded, is odd.
ISONORAFTER|Value1; Value2; [Order]; [Value1; Value2; [Order]]…|Information|Whether the first values come after the second ones in the given order, or are the same.
ISSELECTEDMEASURE|Measure; [Measure]…|Information|In a calculation item, TRUE when the item is applied to one of these measures.
ISTEXT|Value|Information|Whether a value is text.
KEEPFILTERS|Filter|Filter|Applies a CALCULATE filter on top of existing filters instead of replacing them.
LASTDATE|Dates|Time intelligence|The last date in context.
LASTNONBLANK|Column; Expression|Filter|Going up through a column's values, the last where the expression isn't blank.
LCM|Number1; Number2|Math|The smallest whole number that both divide.
LEFT|Text; [NumChars]|Text|Characters from the start of text.
LEN|Text|Text|The number of characters.
LN|Number|Math|The natural logarithm.
LOG10|Number|Math|Which power of 10 a number is: LOG10 ( 1000 ) is 3.
LOG|Number; [Base]|Math|The logarithm in a base (10 by default).
LOOKUPVALUE|ResultColumn; SearchColumn; SearchValue; [SearchColumn; SearchValue]…; [AlternateResult]|Information|The value of a column in the row matching the search values.
LOWER|Text|Text|Text in lower case.
MAX|ColumnOrValue; [Value2]|Aggregation|The largest value in a column, or the larger of two values.
MAXA|Column|Aggregation|The largest value, counting logical values.
MAXX|Table; Expression|Aggregation|The largest value of an expression evaluated for each row.
MEDIAN|Column|Aggregation|The median of a column's numbers.
MEDIANX|Table; Expression|Aggregation|The median of an expression evaluated for each row.
MID|Text; StartNum; NumChars|Text|Characters from the middle of text.
MIN|ColumnOrValue; [Value2]|Aggregation|The smallest value in a column, or the smaller of two values.
MINA|Column|Aggregation|The smallest value, counting logical values.
MINUTE|DateTime|Date and time|The minute of a time.
MINX|Table; Expression|Aggregation|The smallest value of an expression evaluated for each row.
MOD|Number; Divisor|Math|The remainder after division.
MONTH|Date|Date and time|The month, 1 to 12.
MROUND|Number; Multiple|Math|Rounds a number to the nearest multiple.
NAMEOF|Value|Information|The name of a column or measure, as 'Table'[Name] (field parameters use it).
NETWORKDAYS|StartDate; EndDate; [Weekend]|Date and time|The number of working days between two dates, both included (charted doesn't take a holidays table yet).
NEXTDAY|Dates|Time intelligence|The day after the last date.
NEXTMONTH|Dates|Time intelligence|The dates of the next month.
NEXTQUARTER|Dates|Time intelligence|The dates of the next quarter.
NEXTYEAR|Dates|Time intelligence|The dates of the next year.
NOT|Logical|Logical|Reverses TRUE and FALSE.
NOW||Date and time|The current date and time.
ODD|Number|Math|Rounds a number away from zero to the nearest odd integer.
OR|Logical1; Logical2|Logical|TRUE when either argument is TRUE.
PARALLELPERIOD|Dates; NumberOfIntervals; Interval|Time intelligence|The whole period a number of intervals away.
PATH|ID_ColumnName; Parent_ColumnName|Parent and child|The ids from the top of a parent-child hierarchy down to the current row's, joined by vertical bars (in a calculated column).
PATHCONTAINS|Path; Item|Parent and child|TRUE when an item is one of a path's ids.
PATHITEM|Path; Position; [Type]|Parent and child|The id at a position of a path, counting from the top; Type INTEGER returns it as a number.
PATHITEMREVERSE|Path; Position; [Type]|Parent and child|The id at a position of a path, counting from the end.
PATHLENGTH|Path|Parent and child|How many ids a path has.
PERCENTILE.EXC|Column; K|Aggregation|The k-th percentile, exclusive: k must leave a value on each side.
PERCENTILE.INC|Column; K|Aggregation|The k-th percentile, inclusive.
PERCENTILEX.EXC|Table; Expression; K|Aggregation|The k-th percentile of an expression evaluated for each row, exclusive.
PERCENTILEX.INC|Table; Expression; K|Aggregation|The k-th percentile of an expression evaluated for each row, inclusive.
PI||Math|The number π, 3.14159265358979.
POWER|Number; Power|Math|One number to the power of another: POWER ( 2, 3 ) is 8.
PREVIOUSDAY|Dates|Time intelligence|The day before the first date.
PREVIOUSMONTH|Dates|Time intelligence|The dates of the previous month.
PREVIOUSQUARTER|Dates|Time intelligence|The dates of the previous quarter.
PREVIOUSYEAR|Dates|Time intelligence|The dates of the previous year.
PRODUCT|Column|Aggregation|The product of a column's numbers.
PRODUCTX|Table; Expression|Aggregation|The product of an expression evaluated for each row.
QUARTER|Date|Date and time|The quarter, 1 to 4.
QUOTIENT|Numerator; Denominator|Math|How many whole times the denominator goes into the numerator: QUOTIENT ( 7, 2 ) is 3.
RADIANS|Angle|Math|An angle in radians, from one in degrees: 180 gives π.
RANDBETWEEN|Bottom; Top|Math|A random integer between two numbers.
RAND||Math|A random number from 0 up to 1.
RANKX|Table; Expression; [Value]; [Order]; [Ties]|Statistical|The rank of a value among the values of an expression over a table.
RELATED|Column|Relationships|The value of a column in the related table on the one side of a relationship.
RELATEDTABLE|Table|Relationships|The rows of a table on the many side related to the current row.
REMOVEFILTERS|[TableOrColumn]; [Column]…|Filter|Removes filters from tables or columns (in CALCULATE).
REPLACE|OldText; StartNum; NumChars; NewText|Text|Replaces part of text by position.
REPT|Text; NumberTimes|Text|Text repeated a number of times.
RIGHT|Text; [NumChars]|Text|Characters from the end of text.
ROUND|Number; NumDigits|Math|To a number of decimals, with halves away from zero. A negative number of digits rounds to tens, hundreds and so on.
ROUNDDOWN|Number; NumDigits|Math|Rounds towards zero.
ROUNDUP|Number; NumDigits|Math|Rounds away from zero.
SAMEPERIODLASTYEAR|Dates|Time intelligence|The dates shifted back one year.
SEARCH|FindText; WithinText; [StartNum]; [NotFoundValue]|Text|The position of text within text (not case-sensitive).
SECOND|DateTime|Date and time|The seconds of a time, 0 to 59.
SELECTCOLUMNS|Table; Name; Expression; [Name; Expression]…|Table|A table with the given columns.
SELECTEDMEASURE||Information|In a calculation item, the measure the item is applied to.
SELECTEDMEASUREFORMATSTRING||Information|In a calculation item, the format string of the measure the item is applied to.
SELECTEDMEASURENAME||Information|In a calculation item, the name of the measure the item is applied to.
SELECTEDVALUE|Column; [AlternateResult]|Information|The column's value when the filter context leaves exactly one, otherwise the alternate result.
SIGN|Number|Math|1, 0 or -1 for the sign of a number.
SINH|Number|Math|The hyperbolic sine: half of e^x less e^-x.
SIN|Number|Math|The sine of an angle in radians.
SQRTPI|Number|Math|Multiplies by π, then takes the square root.
SQRT|Number|Math|The square root.
STDEV.P|Column|Statistical|The standard deviation of a population.
STDEV.S|Column|Statistical|The standard deviation of a sample.
STDEVX.P|Table; Expression|Statistical|The standard deviation of a population, from an expression per row.
STDEVX.S|Table; Expression|Statistical|The standard deviation of a sample, from an expression per row.
SUBSTITUTE|Text; OldText; NewText; [InstanceNum]|Text|Replaces text by matching.
SUM|Column|Aggregation|The sum of a column's numbers.
ROW|Name; Expression; [Name; Expression…]|Table|A table of one row.
SUMMARIZE|Table; GroupByColumn…; [Name; Expression]…|Table|A table grouped by columns, with optional expressions.
SUMMARIZECOLUMNS|GroupByColumn…; [Filter]…; [Name; Expression]…|Table|A table grouped by columns with expressions, as visuals use.
SUMX|Table; Expression|Aggregation|Works the expression out for each row of a table and adds up the results.
SWITCH|Expression; Value; Result; [Value; Result]…; [Else]|Logical|Returns the result for the first value that matches the expression.
TANH|Number|Math|SINH divided by COSH, always between -1 and 1.
TAN|Number|Math|The tangent of an angle in radians.
TIMEVALUE|TimeText|Date and time|A time from text such as 15:45 or 3:45 PM.
TIME|Hour; Minute; Second|Date and time|A time from hours, minutes and seconds (hours past 24 wrap round).
TODAY||Date and time|The current date.
TOPN|N; Table; [OrderBy]; [Order]…|Table|The top N rows of a table by an expression.
TOTALMTD|Expression; Dates; [Filter]|Time intelligence|An expression over the month to date.
TOTALQTD|Expression; Dates; [Filter]|Time intelligence|An expression over the quarter to date.
TOTALYTD|Expression; Dates; [Filter]; [YearEndDate]|Time intelligence|An expression over the year to date.
TREATAS|Table; Column…|Filter|Applies the rows of a table as filters on unrelated columns.
TRIM|Text|Text|Removes spaces from both ends and repeated spaces between words.
TRUE||Logical|TRUE, written as a function.
TRUNC|Number; [NumDigits]|Math|Truncates to an integer or digits.
UNICHAR|Number|Text|The character with a Unicode number.
UNICODE|Text|Text|The Unicode number of the first character of text.
UPPER|Text|Text|Text in upper case.
USERCULTURE||Information|The language of the person who looks at the report: always en-US in charted.
USERELATIONSHIP|ColumnName1; ColumnName2|Relationships|Uses an inactive relationship for the duration of a CALCULATE.
UTCNOW||Date and time|The current date and time in UTC.
UTCTODAY||Date and time|The current date in UTC.
VALUE|Text|Text|Converts text to a number.
VALUES|TableOrColumn|Table|The distinct values of a column (with the blank row when unmatched rows exist), or a table's rows.
VAR.P|Column|Statistical|The variance of a population.
VAR.S|Column|Statistical|The variance of a sample.
VARX.P|Table; Expression|Statistical|The variance of a population, from an expression per row.
VARX.S|Table; Expression|Statistical|The variance of a sample, from an expression per row.
WEEKDAY|Date; [ReturnType]|Date and time|The day of the week.
WEEKNUM|Date; [ReturnType]|Date and time|Which week of its year a date is in. Unless ReturnType says otherwise, 1 January is in week 1 and weeks start on Sunday.
YEAR|Date|Date and time|The year of a date.
YEARFRAC|StartDate; EndDate; [Basis]|Date and time|The fraction of a year between two dates.";

/// Every function charted knows, in alphabetical order.
pub fn functions() -> Vec<FunctionDoc> {
    let mut out: Vec<FunctionDoc> = TABLE
        .lines()
        .filter_map(|l| {
            let mut p = l.splitn(4, '|');
            let name = p.next()?;
            let params = p.next()?;
            Some(FunctionDoc {
                name,
                params: params
                    .split(';')
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .collect(),
                category: p.next()?,
                description: p.next()?,
                supported: crate::bind::supported(name),
            })
        })
        .collect();
    out.sort_by_key(|f| f.name);
    out
}

pub fn function(name: &str) -> Option<FunctionDoc> {
    functions()
        .into_iter()
        .find(|f| f.name.eq_ignore_ascii_case(name))
}

/// docs/dax-support.md: which functions charted evaluates, generated from the catalog.
pub fn support_markdown() -> String {
    use std::fmt::Write;
    let all = functions();
    let supported: Vec<&FunctionDoc> = all.iter().filter(|f| f.supported).collect();
    let mut out = String::from(
        "<!-- Generated from crates/dax/src/catalog.rs; run `CHARTED_UPDATE_DOCS=1 cargo test -p charted-dax` to refresh. -->\n\
         # DAX support\n\n\
         charted evaluates DAX by compiling each visual's measures to one SQL query for DuckDB. \
         Every function below is checked against a reference interpreter on a fixture model \
         (golden tests plus thousands of randomly generated measures).\n\n",
    );
    let _ = writeln!(out, "## Evaluated ({} functions)\n", supported.len());
    let mut cats: Vec<&str> = supported.iter().map(|f| f.category).collect();
    cats.sort();
    cats.dedup();
    for c in cats {
        let _ = writeln!(out, "### {c}\n\n| Function | Description |\n|---|---|");
        for f in supported.iter().filter(|f| f.category == c) {
            let _ = writeln!(out, "| `{}` | {} |", f.signature(), f.description);
        }
        out.push('\n');
    }
    out.push_str(
        "Also: `VAR … RETURN`, `IN { … }`, arithmetic, comparison, `&&`, `||` and `&` operators, \
         and blank semantics as in Power BI (blank + 1 = 1, blank = 0 is TRUE, DIVIDE by blank is blank).\n\n\
         ## Semantics and limits\n\n\
         - **Filter context.** Visual groupings, slicers and page/report filters, CALCULATE filter \
           arguments (Boolean, table, ALL/REMOVEFILTERS/ALLEXCEPT/ALLSELECTED, KEEPFILTERS, \
           VALUES as a filter) and context transition in iterators behave as in Power BI. \
           KEEPFILTERS around an iterated table (`SUMX ( KEEPFILTERS ( ALL ( … ) ), … )`) \
           makes its rows narrow the filters rather than replace them.\n\
         - **Automatic dates.** `Sales[Date].[Month]` (Year, Quarter, QuarterNo, Month, \
           MonthNo, Day, Date, by their names in the file's language) reads the hidden date \
           table a Power BI file has for that column, wherever a column can stand. A column \
           without one says so.\n\
         - **Relationships.** Active many-to-one and one-to-one relationships filter from the one \
           side to the many side; *Both* also filters the other way. USERELATIONSHIP switches an \
           inactive relationship on inside CALCULATE. Changes that would give filters two active \
           paths between tables are refused, as in Power BI. A many-to-many \
           relationship filters by its keys, from its *to* table to its *from* table or both \
           ways: a row counts once however many rows match it, rows that match none are left \
           out of any filter through it (there is no blank row), and RELATED, SUMMARIZE and \
           ALL of the table don't follow it. Not checked against Power BI yet.\n\
         - **Calculated columns** are evaluated per row of their table with no filters, and \
           stored with the data. They may aggregate: `CALCULATE ( SUM ( Sales[Amount] ) )` and \
           measures transition the row into a filter (on every column the row has), \
           `SUM ( Sales[Amount] )` alone is the grand total, RELATEDTABLE, ALLEXCEPT shares, \
           RANKX, EARLIER and variables work as in Power BI. They are recomputed on load, \
           refresh and edits, as set-based SQL (a 20,000-row EARLIER rank takes about 0.3 s).\n\
         - **FILTER as a CALCULATE filter** may test measures and values from the outer \
           context, as running totals do: \
           `FILTER ( ALLSELECTED ( 'Date'[Date] ), 'Date'[Date] <= MAX ( 'Date'[Date] ) )`. \
           A filter on the date column of a marked date table (or on a date column that is \
         the key a relationship leads to) replaces every filter on that table, as SQLBI \
         describes it for Power BI (what hasn't been tried there is in \
         [KNOWN-LIMITS.md](KNOWN-LIMITS.md)). As a table, \
           ALLSELECTED returns the rows visible without the visual's own grouping.\n\
         - **DATESINPERIOD and DATESBETWEEN** take any date expression for their ends \
           (`MAX ( 'Date'[Date] )`, `EOMONTH ( MAX ( 'Date'[Date] ), -1 )`, `TODAY ()`, a \
           variable), evaluated in the outer filter context; a blank end of DATESBETWEEN is \
           open. **DATEADD** also takes one date, `LASTDATE ( 'Date'[Date] )` or FIRSTDATE, and \
           then any number to shift by. Time-intelligence tables can be iterated \
           (`AVERAGEX ( DATESINPERIOD ( … ), [Sales] )`) as well as used as filters.\n\
         - **RANKX** ranks with blank as zero (or empty text), descending by default; ties \
           share a rank and skip the next ones unless DENSE. The value argument may be left \
           out (`RANKX ( T, e, , ASC )`).\n\
         - **TOPN** keeps the rows tied at the cut (so it can return more than N). It orders \
           descending by default. A blank order value sorts between zero and the negatives, \
           so it does not tie with zero; RANKX still treats blank as zero. TOPN works as a \
           CALCULATE filter or an iterated table. In one case Power BI adds up all the rows of \
           `SUMX ( TOPN ( … ), … )` instead of the top ones, and charted doesn't (KNOWN-LIMITS.md). **CONCATENATEX** takes its delimiter as text. An order expression \
           sorts the rows (blank as zero or empty text). `VALUES` / `ALL` / `ALLSELECTED` of \
           one text column follow that column's storage order when there is no order expression: a blank stored in the column comes first, \
           then the other values in the order they first appear, and a blank that exists only \
           on the relationship's blank row comes last. With an order expression, up to seven rows \
           keep that order where they tie, and longer lists tie as Power BI's own sort leaves them \
           (checked with up to nine values, descending). Any other source breaks ties by the text.\n\
         - **LOOKUPVALUE** finds the rows whose search columns equal the values (evaluated \
           where it is called), ignoring the filter context, and returns the result column's value; \
           several different values are an error unless there is an alternate result. \
           **CALCULATETABLE** and **RELATEDTABLE** read their rows in the changed context \
           and can be iterated or used as filters.\n\
         - **FIRSTNONBLANK** and **LASTNONBLANK** test their expression for each visible value \
           of the column, in a row context: a measure or CALCULATE sees that value, a plain \
           `SUM` doesn't. They are a table of one row (a filter, or to iterate) or, where a \
           value is needed, that value. The column's blank value is never the one.\n\
         - **ADDCOLUMNS, SELECTCOLUMNS, SUMMARIZE and SUMMARIZECOLUMNS** can be iterated and \
           used as calculated tables; their new columns are named `[Name]` in expressions \
           over them. SUMMARIZE's and SUMMARIZECOLUMNS' new columns are evaluated in each \
           group's filter context; SUMMARIZECOLUMNS crosses the visible values of each \
           table's group columns and leaves out rows whose new columns are all blank. \
           **CALENDAR** and **GENERATESERIES** make a `Date` or `Value` column.\n\
         - **TREATAS** works as a CALCULATE filter whose columns are of one table, from a \
           list, from columns of a model table (`VALUES`, `ALL`) or from new columns; values the columns \
           don't have are dropped.\n\
         - **PATH** is for calculated columns: a parent that isn't a row heads the path, \
           and a loop is an error, as in Power BI. **PATHITEM** with INTEGER reads the id as a number.\n\
         - **Table variables** (`VAR _top = TOPN ( 5, VALUES ( … ), [Sales] )`) are evaluated \
           in the filter context where they are defined and keep those rows wherever they are \
           used: iterated, counted, filtered further, searched with `IN` or TREATAS, or as a \
           CALCULATE filter, inside another CALCULATE or iterator too. Power BI refuses many \
           names for them, `top` and `key` among others: the editor warns, and suggests one it \
           accepts (`_top`).\n\
         - **Whole rows of a table as a filter** (`Sales`, `FILTER ( Sales, … )`, \
           `FILTER ( ALL ( Sales ), … )`) filter the tables those rows look up as well, and \
           replace the filters those had, as Power BI's expanded tables do: \
           `CALCULATE ( COUNTROWS ( Product ), Sales )` counts the products sold.\n\
         - **A table of one cell** can stand where a value is needed: `VALUES`, `DISTINCT`, \
           `FILTER`, `TOPN`, `CALCULATETABLE`, `SELECTCOLUMNS`, `SUMMARIZE`, `ROW`, `DATEADD`, \
           `SAMEPERIODLASTYEAR`, `PREVIOUSDAY` or `NEXTDAY` with one \
           column, or a variable that holds such a table. No rows give blank, several an \
           error.\n\
         - **VAR inside a table expression** (`GENERATE ( …, VAR d = T[Days] RETURN FILTER ( … ) )`) \
           works for values made of the current rows' columns, constants and other variables. One \
           that depends on the filters can be used in the context it was defined in only.\n\
         - **IN** takes a list of values or a table expression with as many columns as values.\n\
         - **GENERATE** evaluates its second table in the row context of each row of the \
           first, and leaves out rows with nothing in the second. **CROSSJOIN** has \
           every combination of its tables' rows.\n\
         - **DATATABLE** takes constants of its column types; dates are written \
           `\"2025-01-31\"` or `\"2025-01-31 10:30:00\"`. **ROW** is a table of one row.\n\
         - **Filters over several columns**, of one table or more (`FILTER ( Product, … )`, \
           `SUMMARIZE ( Sales, Product[Category], 'Date'[Year] )`), lose only the columns a \
           later filter or row replaces, and keep the values the others have.\n\
         - **ISFILTERED** is about filters on the column itself (or any column of the table), \
           **ISCROSSFILTERED** also about those on the rest of its table and on tables that \
           filter it. After context transition every column of the row's table and of the \
           tables it looks up counts as filtered.\n\
         - **CALCULATE in a row context** turns the current rows into filters once; its own \
           filters may then replace them, for the measures inside it too \
           (`SUMX ( VALUES ( T[c] ), CALCULATE ( [Sales], ALL ( T[c] ) ) )` adds up the total).\n\
         - **Table constructors** `{ 1, 2, 3 }` (a `Value` column) and `{ ( \"a\", 1 ), ( \"b\", 2 ) }` \
           (`Value1`, `Value2`…) can be iterated and used as calculated tables; **NAMEOF** gives \
           a column's or measure's name as `'Table'[Name]`. Together they make field parameters.\n\
         - **SELECTEDMEASURE, SELECTEDMEASURENAME, SELECTEDMEASUREFORMATSTRING and \
           ISSELECTEDMEASURE** work in calculation items, which apply to the measures a visual \
           shows (not to measures those measures use).\n\
         - **FORMAT** follows Power BI's format strings (those of Visual Basic), with one \
           engine behind the SQL and the reference interpreter: the named formats (General \
           Number, Currency, Fixed, Standard, Percent, Scientific, Yes/No, True/False, On/Off, \
           General Date, Long Date, Medium Date, Short Date, Long Time, Medium Time, Short \
           Time), custom number formats (`0 # . , %`, `E+` and `E-`, commas that scale by a \
           thousand, text in quotes or after a backslash, and up to four sections separated \
           by `;`; commas after the decimal point do nothing, and the point is written even with no \
           decimals after it), and custom date and time formats (`d dd ddd dddd ddddd dddddd w ww m mm mmm \
           mmmm q y yy yyyy h hh n nn s ss ttttt c AM/PM am/pm A/P a/p AMPM`; `m` after an hour \
           is minutes, else the month; codes are read without regard to case). The format \
           string and the locale may be computed. A blank value gives empty text, and text \
           passes through unchanged. The third argument takes en-US (the default), en-GB, \
           en-AU, en-NZ, de-DE, fr-FR, es-ES, it-IT, nl-NL, da-DK and pt-BR. en-US is checked \
           against Power BI; of the others only a few formats are (KNOWN-LIMITS.md).\n\
         - **IFERROR and ISERROR** catch an error raised by the value's own expression: a \
           failed conversion (VALUE, DATEVALUE), FIND or SEARCH that finds nothing, ERROR, \
           an invalid argument, a number divided by zero, and the same inside \
           measures the expression refers to, or row by row inside an iterator \
           (`SUMX ( t, IFERROR ( … ) )`). An error raised while an iterator or aggregate \
           inside the value reads its rows (`IFERROR ( SUMX ( t, VALUE ( … ) ), 0 )`) is \
           not caught, nor is a percentile out of range, as in Power BI: the visual shows the \
           error, never a wrong value. A date shift over a selection with gaps isn't caught, as in Power BI. Without \
           them, dividing by zero gives Infinity or NaN, not an error. **ERROR** stops the measure with its message.\n\
         - **MEDIAN and PERCENTILE** leave out a column's blank values. In MEDIANX and \
           PERCENTILEX blanks count, as the lowest values, also those of a column.\n\
         - **Text functions** treat blank as empty text; MIN and MAX of two numbers treat \
           blank as zero unless both are blank.\n\
         - A measure that is never blank shows a row only where the visual's tables have data \
           (Power BI shows every combination for some such measures).\n\n",
    );
    let others: Vec<&FunctionDoc> = all.iter().filter(|f| !f.supported).collect();
    let _ = writeln!(
        out,
        "## Recognised, not yet evaluated ({})\n\nThese parse, autocomplete and show their signatures in the editor; using one in a measure reports that it is not supported yet.\n",
        others.len()
    );
    let _ = writeln!(
        out,
        "{}",
        others
            .iter()
            .map(|f| format!("`{}`", f.name))
            .collect::<Vec<_>>()
            .join(", ")
    );
    out
}

#[cfg(test)]
mod tests {
    #[test]
    fn every_known_function_is_documented() {
        let docs = super::functions();
        let library = crate::library::LibFn::ALL.iter().map(|f| f.name());
        let names: Vec<&str> = crate::bind::SUPPORTED
            .iter()
            .chain(crate::bind::KNOWN)
            .copied()
            .chain(library)
            .collect();
        for (i, name) in names.iter().enumerate() {
            assert!(!names[..i].contains(name), "{name} is listed twice");
            assert!(
                docs.iter().any(|d| d.name == *name),
                "{name} has no entry in the catalog"
            );
        }
        assert_eq!(docs.len(), names.len());
    }

    #[test]
    fn dax_support_doc_is_current() {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../docs/dax-support.md");
        let want = super::support_markdown();
        if std::env::var_os("CHARTED_UPDATE_DOCS").is_some() {
            std::fs::write(path, &want).unwrap();
        }
        let have = std::fs::read_to_string(path).unwrap_or_default();
        assert!(
            have == want,
            "docs/dax-support.md is out of date; run CHARTED_UPDATE_DOCS=1 cargo test -p charted-dax"
        );
    }
}
