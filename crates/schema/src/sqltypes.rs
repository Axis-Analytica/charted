//! What the types of PostgreSQL, SQL Server, MySQL and Snowflake are here.

use charted_model::DataType;

use crate::token::{Tok, Token};

/// A type as it was written, and what it is here (none when charted doesn't know it).
#[derive(Debug, Clone, PartialEq)]
pub struct TypeRead {
    pub text: String,
    pub data_type: Option<DataType>,
    /// The values of an ENUM.
    pub values: Vec<String>,
}

/// Reads the type at `*at`, moving past it. None when there is no type there.
pub fn read(tokens: &[Token], at: &mut usize) -> Option<TypeRead> {
    let mut base = tokens.get(*at)?.name()?.to_string();
    let mut text = base.clone();
    *at += 1;
    // `pg_catalog.int4`, `[sys].[sysname]`.
    while tokens.get(*at).is_some_and(|t| t.sym('.')) {
        let part = tokens.get(*at + 1)?.name()?;
        base = part.to_string();
        text = format!("{text}.{part}");
        *at += 2;
    }
    let low = base.to_ascii_lowercase();
    let more: &[&str] = match low.as_str() {
        "double" => &["precision", "unsigned", "zerofill"],
        "character" | "char" | "nchar" => &["varying", "large", "object"],
        "national" => &["character", "char", "varchar", "varying"],
        "bit" => &["varying"],
        "long" => &["varchar", "raw"],
        "timestamp" | "time" => &["with", "without", "local", "time", "zone"],
        "interval" => &["year", "month", "day", "hour", "minute", "second", "to"],
        _ => &["unsigned", "signed", "zerofill"],
    };
    let mut words = Vec::new();
    let mut args: Vec<&Token> = Vec::new();
    let mut had_args = false;
    let mut array = false;
    while let Some(t) = tokens.get(*at) {
        if t.sym('(') && !had_args {
            had_args = true;
            *at += 1;
            let mut inner = String::new();
            // A type's arguments don't nest.
            while let Some(t) = tokens.get(*at) {
                *at += 1;
                if t.sym(')') {
                    break;
                }
                if inner.len() < 200 {
                    inner.push_str(&t.shown());
                }
                args.push(t);
            }
            text = format!("{text}({inner})");
        } else if t.tok == Tok::Array {
            array = true;
            text.push_str("[]");
            *at += 1;
        } else if t.is_any(more) {
            let w = t.name().unwrap_or_default().to_ascii_lowercase();
            text = format!("{text} {w}");
            words.push(w);
            *at += 1;
        } else {
            break;
        }
    }
    let number = |i: usize| match args.iter().filter(|t| !t.sym(',')).nth(i).map(|t| &t.tok) {
        Some(Tok::Number(n)) => n.parse::<u32>().ok(),
        _ => None,
    };
    let data_type = if array {
        Some(DataType::String)
    } else {
        known(&low, &words, number(0), number(1))
    };
    let values = if matches!(low.as_str(), "enum" | "set") {
        distinct(args.iter().filter_map(|t| match &t.tok {
            Tok::Text(s) => Some(s.clone()),
            _ => None,
        }))
    } else {
        Vec::new()
    };
    Some(TypeRead {
        text,
        data_type,
        values,
    })
}

/// The values a column can have, each once. They are written into the rows, thousands of
/// times, so a text too long to be one is left out.
pub fn distinct(found: impl Iterator<Item = String>) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for v in found.filter(|v| v.chars().count() <= 200) {
        if out.len() == 50 {
            break;
        }
        if !out.contains(&v) {
            out.push(v);
        }
    }
    out
}

fn known(base: &str, words: &[String], size: Option<u32>, scale: Option<u32>) -> Option<DataType> {
    use DataType::*;
    let has = |w: &str| words.iter().any(|x| x == w);
    Some(match base {
        // MySQL's way to write a yes or no.
        "tinyint" if size == Some(1) => Boolean,
        "bit" if size.is_none_or(|s| s == 1) && !has("varying") => Boolean,
        "bool" | "boolean" => Boolean,
        "int" | "integer" | "bigint" | "smallint" | "tinyint" | "mediumint" | "byteint"
        | "int1" | "int2" | "int3" | "int4" | "int8" | "serial" | "bigserial" | "smallserial"
        | "serial2" | "serial4" | "serial8" | "year" | "whole" | "int64" => Int64,
        "money" | "smallmoney" | "currency" => Decimal,
        // Snowflake's NUMBER is a whole number unless it has a scale.
        "number" if size.is_none() => Int64,
        "decimal" | "numeric" | "dec" | "number" | "fixed" => match (size, scale) {
            (Some(_), None | Some(0)) => Int64,
            _ => Decimal,
        },
        "float" | "float4" | "float8" | "real" | "double" | "binary_float" | "binary_double"
        | "decfloat" => Double,
        "char" | "character" | "nchar" | "national" | "varchar" | "nvarchar" | "varchar2"
        | "nvarchar2" | "bpchar" | "text" | "ntext" | "tinytext" | "mediumtext" | "longtext"
        | "string" | "clob" | "nclob" | "citext" | "name" | "sysname" | "long" | "uuid"
        | "uniqueidentifier" | "enum" | "set" | "json" | "jsonb" | "xml" | "variant" | "object"
        | "array" | "inet" | "cidr" | "macaddr" | "interval" => String,
        "date" => Date,
        "time" => Time,
        "timestamp" if has("zone") && !has("without") => DateTimeTz,
        "datetimeoffset" | "timestamptz" | "timestamp_tz" | "timestamp_ltz" => DateTimeTz,
        "datetime" | "datetime2" | "smalldatetime" | "timestamp" | "timestamp_ntz" => DateTime,
        "bit" | "binary" | "varbinary" | "bytea" | "blob" | "tinyblob" | "mediumblob"
        | "longblob" | "image" | "rowversion" | "raw" => Binary,
        _ => return None,
    })
}

/// A type written in a plain list, where people also write what it is in words.
pub fn plain(text: &str) -> Option<TypeRead> {
    let low = text.trim().to_ascii_lowercase();
    let said = match low.as_str() {
        "whole number" | "whole" | "integer number" | "int64" => Some(DataType::Int64),
        "number" | "decimal" | "decimal number" | "percentage" | "percent" => {
            Some(DataType::Double)
        }
        "fixed decimal" | "fixed decimal number" | "currency" | "money" => Some(DataType::Decimal),
        "true/false" | "yes/no" | "logical" => Some(DataType::Boolean),
        "date/time" | "date and time" | "date time" => Some(DataType::DateTime),
        "text" | "string" => Some(DataType::String),
        _ => None,
    };
    if said.is_some() {
        return Some(TypeRead {
            text: text.trim().to_string(),
            data_type: said,
            values: Vec::new(),
        });
    }
    let tokens = crate::token::tokens(text).list;
    let mut at = 0;
    let t = read(&tokens, &mut at)?;
    (at == tokens.len() && t.data_type.is_some()).then_some(t)
}

/// The most characters a type written like `varchar(20)` holds.
pub fn text_size(sql_type: &str) -> Option<usize> {
    let low = sql_type.to_ascii_lowercase();
    let (base, rest) = low.split_once('(')?;
    if !base.contains("char") {
        return None;
    }
    let size = rest.split([',', ')']).next()?.trim().parse().ok();
    // No key fits in varchar(0): what holds nothing says nothing.
    size.filter(|n| *n > 0)
}

/// The largest number a small integer or `decimal(5,2)` holds.
pub fn number_limit(sql_type: &str) -> Option<f64> {
    let low = sql_type.to_ascii_lowercase();
    let base = low.split(['(', ' ']).next()?;
    match base {
        "tinyint" => return Some(127.0),
        "smallint" | "int2" | "smallserial" => return Some(32_000.0),
        "decimal" | "numeric" | "number" | "dec" => {}
        _ => return None,
    }
    let mut args = low.split_once('(')?.1.split([',', ')']);
    let size: i32 = args.next()?.trim().parse().ok()?;
    let scale: i32 = args.next().and_then(|s| s.trim().parse().ok()).unwrap_or(0);
    let digits = size.saturating_sub(scale);
    (0..=18)
        .contains(&digits)
        .then(|| 10f64.powi(digits) - 10f64.powi(-scale.clamp(0, 6)))
}
