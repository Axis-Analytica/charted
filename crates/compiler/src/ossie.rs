//! Generates the `OSSIE_SQL_2026` expression written next to each measure's DAX, so
//! tools without DAX can evaluate it. Columns are `"Dataset"."Field"` (Ossie names),
//! referenced measures are expanded inline (Ossie metrics cannot refer to each other).
//! Measures that cannot be expressed this way get no generated expression.

use charted_dax::{AggFunc, BinaryOp, Bound, LibFn, ScalarFunc, TableExpr, UnaryOp};
use charted_model::{Id, Model};

use crate::quote::{ident, string};

pub fn measure_sql(model: &Model, measure: &str) -> Option<String> {
    expand(model, measure, &mut Vec::new())
}

fn expand(model: &Model, id: &str, stack: &mut Vec<Id>) -> Option<String> {
    if stack.iter().any(|s| s == id) {
        return None;
    }
    let m = model
        .tables
        .iter()
        .flat_map(|t| &t.measures)
        .find(|m| m.id == id)?;
    let (bound, _) = charted_dax::check_model_measure(model, m);
    stack.push(id.to_string());
    let out = sql(model, &bound?, stack);
    stack.pop();
    out
}

fn column(model: &Model, table: &str, column: &str) -> Option<String> {
    let t = model.table(table)?;
    let c = t.column(column)?;
    Some(format!("{}.{}", ident(&t.name), ident(&c.name)))
}

fn sql(model: &Model, b: &Bound, stack: &mut Vec<Id>) -> Option<String> {
    Some(match b {
        Bound::Number(n) => n.to_string(),
        Bound::Whole(n) => n.to_string(),
        Bound::Text(s) => string(s),
        Bound::Bool(v) => v.to_string().to_uppercase(),
        Bound::Blank => "NULL".into(),
        Bound::Column { table, column: c } => column(model, table, c)?,
        Bound::Measure { measure, .. } => format!("({})", expand(model, measure, stack)?),
        // Only aggregates over a whole table translate; filter context changes do not.
        Bound::Aggregate {
            func,
            arg,
            source: TableExpr::Table(_),
            param: None,
        } => {
            let x = match arg {
                Some(a) => sql(model, a, stack)?,
                None => "*".into(),
            };
            match func {
                AggFunc::Sum => format!("SUM({x})"),
                AggFunc::Average => format!("AVG({x})"),
                AggFunc::Min => format!("MIN({x})"),
                AggFunc::Max => format!("MAX({x})"),
                AggFunc::Count | AggFunc::CountRows => format!("COUNT({x})"),
                AggFunc::DistinctCount => format!("COUNT(DISTINCT {x})"),
                AggFunc::CountBlank => format!("SUM(CASE WHEN {x} IS NULL THEN 1 ELSE 0 END)"),
                _ => return None,
            }
        }
        Bound::Call { func, args } => {
            let a = args
                .iter()
                .map(|x| sql(model, x, stack))
                .collect::<Option<Vec<_>>>()?;
            match func {
                ScalarFunc::Divide => format!(
                    "CASE WHEN {b} = 0 OR {b} IS NULL THEN {alt} ELSE {x} / {b} END",
                    x = a[0],
                    b = a[1],
                    alt = a.get(2).map(String::as_str).unwrap_or("NULL")
                ),
                ScalarFunc::If => format!(
                    "CASE WHEN {} THEN {} ELSE {} END",
                    a[0],
                    a[1],
                    a.get(2).map(String::as_str).unwrap_or("NULL")
                ),
                ScalarFunc::Lib(f) => lib(*f, &a)?,
                ScalarFunc::Coalesce => format!("COALESCE({})", a.join(", ")),
                ScalarFunc::And => format!("({} AND {})", a[0], a[1]),
                ScalarFunc::Or => format!("({} OR {})", a[0], a[1]),
                ScalarFunc::Not => format!("(NOT {})", a[0]),
                ScalarFunc::IsBlank => format!("({} IS NULL)", a[0]),
                ScalarFunc::Year => format!("EXTRACT(YEAR FROM {})", a[0]),
                ScalarFunc::Month => format!("EXTRACT(MONTH FROM {})", a[0]),
                ScalarFunc::Day => format!("EXTRACT(DAY FROM {})", a[0]),
                ScalarFunc::Quarter => format!("EXTRACT(QUARTER FROM {})", a[0]),
                ScalarFunc::Substitute if a.len() == 3 => {
                    format!("REPLACE({}, {}, {})", a[0], a[1], a[2])
                }
                // Blank handling (MIN/MAX), space collapsing (TRIM), date overflow and
                // format strings have no portable SQL spelling: no generated expression.
                ScalarFunc::Min
                | ScalarFunc::Max
                | ScalarFunc::Substitute
                | ScalarFunc::Format
                | ScalarFunc::IfError
                | ScalarFunc::IsError
                | ScalarFunc::Error
                | ScalarFunc::Date
                | ScalarFunc::EoMonth
                | ScalarFunc::Today
                | ScalarFunc::Now
                | ScalarFunc::UtcNow
                | ScalarFunc::UtcToday
                | ScalarFunc::Weekday
                | ScalarFunc::EDate
                | ScalarFunc::DateDiff(_) => return None,
            }
        }
        Bound::Unary { op, expr } => {
            let e = sql(model, expr, stack)?;
            match op {
                UnaryOp::Neg => format!("-({e})"),
                UnaryOp::Plus => e,
                UnaryOp::Not => format!("(NOT {e})"),
            }
        }
        Bound::Related { .. }
        | Bound::Var(_)
        | Bound::Let { .. }
        | Bound::LetTable { .. }
        | Bound::Aggregate { .. }
        | Bound::Rank { .. }
        | Bound::ConcatX { .. }
        | Bound::Earlier { .. }
        | Bound::Path { .. }
        | Bound::Ext { .. }
        | Bound::Calculate { .. }
        | Bound::Info { .. }
        | Bound::Switch { .. }
        | Bound::In { .. } => return None,
        Bound::Binary { op, left, right } => {
            let (l, r) = (sql(model, left, stack)?, sql(model, right, stack)?);
            let sym = match op {
                BinaryOp::Add => "+",
                BinaryOp::Sub => "-",
                BinaryOp::Mul => "*",
                BinaryOp::Div => "/",
                BinaryOp::Pow => return Some(format!("POWER({l}, {r})")),
                BinaryOp::Concat => "||",
                BinaryOp::Eq | BinaryOp::StrictEq => "=",
                BinaryOp::Ne => "<>",
                BinaryOp::Lt => "<",
                BinaryOp::Le => "<=",
                BinaryOp::Gt => ">",
                BinaryOp::Ge => ">=",
                BinaryOp::And => "AND",
                BinaryOp::Or => "OR",
                BinaryOp::In => return None,
            };
            format!("({l} {sym} {r})")
        }
    })
}

/// A library function in Ossie's SQL, or None when it has no portable spelling (space
/// collapsing in TRIM, MOD's sign rule).
fn lib(f: LibFn, a: &[String]) -> Option<String> {
    let n = || a.get(1).map_or("1", |n| n.as_str());
    Some(match f {
        LibFn::Abs => format!("ABS({})", a[0]),
        LibFn::Round => format!("ROUND({}, {})", a[0], a[1]),
        LibFn::Int => format!("FLOOR({})", a[0]),
        LibFn::Upper => format!("UPPER({})", a[0]),
        LibFn::Lower => format!("LOWER({})", a[0]),
        LibFn::Len => format!("CHAR_LENGTH({})", a[0]),
        LibFn::Left => format!("LEFT({}, {})", a[0], n()),
        LibFn::Right => format!("RIGHT({}, {})", a[0], n()),
        LibFn::Mid => format!("SUBSTRING({}, {}, {})", a[0], a[1], a[2]),
        LibFn::Trim
        | LibFn::Mod
        | LibFn::Value
        | LibFn::PathLength
        | LibFn::PathItem
        | LibFn::PathItemReverse
        | LibFn::PathContains
        | LibFn::IsNumber
        | LibFn::IsText
        | LibFn::IsNonText
        | LibFn::IsLogical
        | LibFn::IsEven
        | LibFn::IsOdd
        | LibFn::BitAnd
        | LibFn::BitOr
        | LibFn::BitXor
        | LibFn::BitLShift
        | LibFn::BitRShift
        | LibFn::Hour
        | LibFn::Minute
        | LibFn::Second
        | LibFn::Time
        | LibFn::TimeValue
        | LibFn::DateValue
        | LibFn::WeekNum
        | LibFn::YearFrac
        | LibFn::NetworkDays
        | LibFn::Find
        | LibFn::Search
        | LibFn::ContainsString
        | LibFn::ContainsStringExact
        | LibFn::Exact
        | LibFn::Replace
        | LibFn::Rept
        | LibFn::Fixed
        | LibFn::Unichar
        | LibFn::Unicode
        | LibFn::CombineValues
        | LibFn::Ceiling
        | LibFn::Floor
        | LibFn::IsoCeiling
        | LibFn::RoundUp
        | LibFn::RoundDown
        | LibFn::Trunc
        | LibFn::MRound
        | LibFn::Even
        | LibFn::Odd
        | LibFn::Sqrt
        | LibFn::SqrtPi
        | LibFn::Power
        | LibFn::Exp
        | LibFn::Ln
        | LibFn::Log
        | LibFn::Log10
        | LibFn::Sign
        | LibFn::Quotient
        | LibFn::Fact
        | LibFn::Gcd
        | LibFn::Lcm
        | LibFn::Degrees
        | LibFn::Radians
        | LibFn::Sin
        | LibFn::Cos
        | LibFn::Tan
        | LibFn::Cot
        | LibFn::Asin
        | LibFn::Acos
        | LibFn::Atan
        | LibFn::Acot
        | LibFn::Sinh
        | LibFn::Cosh
        | LibFn::Tanh
        | LibFn::Coth
        | LibFn::Asinh
        | LibFn::Acosh
        | LibFn::Atanh
        | LibFn::Acoth
        | LibFn::Currency
        | LibFn::Rand
        | LibFn::RandBetween => return None,
    })
}
