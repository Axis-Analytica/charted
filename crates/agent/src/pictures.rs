//! Pictures that measures write (SVG), as the agent is told of them: whether one draws and,
//! if not, why. What it holds is never given: a line has a point for every month, so its
//! text lists values, which need data access.

use charted_model::{FieldRef, Model, Projection};
use serde_json::{Map, Value};

use crate::tools::{Fail, Res};

/// Whether a field is a measure whose values are pictures.
pub fn is_picture(m: &Model, p: &Projection) -> bool {
    let FieldRef::Measure { table, measure } = &p.field else {
        return false;
    };
    (m.table(table))
        .and_then(|t| t.measures.iter().find(|x| x.id == *measure))
        .is_some_and(|x| x.data_category() == Some("ImageUrl"))
}

/// Rows (JSON objects) with what is said of each picture in place of it.
pub fn told(rows: Vec<String>, pictures: &[String]) -> Res<Vec<String>> {
    if pictures.is_empty() {
        return Ok(rows);
    }
    rows.into_iter()
        .map(|row| {
            let mut row: Map<String, Value> =
                serde_json::from_str(&row).map_err(|e| Fail(e.to_string()))?;
            for name in pictures {
                // A name that isn't there would leave a picture's text in the answer.
                let v = (row.get_mut(name)).ok_or_else(|| Fail(format!("no column {name}")))?;
                *v = Value::String(say(v));
            }
            Ok(Value::Object(row).to_string())
        })
        .collect()
}

fn say(v: &Value) -> String {
    match v {
        Value::Null => "blank: no picture".into(),
        Value::String(s) => match problems(s) {
            p if p.is_empty() => "picture: draws".into(),
            p => format!("picture with a problem: {}", p.join("; ")),
        },
        _ => "not a picture: a number, not text that starts with data:image/".into(),
    }
}

/// What keeps a picture from drawing, in charted or in Power BI. Nothing of its text is
/// repeated.
fn problems(text: &str) -> Vec<String> {
    let text = text.trim_start();
    let lower = text.get(..40).unwrap_or(text).to_ascii_lowercase();
    if lower.starts_with("http://") || lower.starts_with("https://") {
        return vec!["a web address, which charted shows as text; write the picture itself".into()];
    }
    let Some(kind) = lower.strip_prefix("data:image/") else {
        return vec!["the text doesn't start with data:image/".into()];
    };
    let Some((head, body)) = text.split_once(',') else {
        return vec!["no comma after the type (data:image/svg+xml;utf8,<svg …)".into()];
    };
    if !kind.starts_with("svg+xml") || head.to_ascii_lowercase().ends_with(";base64") {
        return Vec::new();
    }
    let mut out = Vec::new();
    if body.contains('#') {
        out.push("# must be written %23, or Power BI can cut the picture there".into());
    }
    let (svg, bare) = decoded(body);
    if bare {
        out.push("% must be written %25".into());
    }
    let doc = match roxmltree::Document::parse(&svg) {
        Ok(d) => d,
        Err(e) => {
            let at = e.pos();
            out.push(format!(
                "not well-formed XML at line {}, character {}: look for an unclosed tag or quote, or & and < in a name (write &amp; and &lt;)",
                at.row, at.col
            ));
            return out;
        }
    };
    let root = doc.root_element();
    if root.tag_name().name() != "svg" {
        out.push("the outermost tag isn't <svg>".into());
    } else if root.tag_name().namespace() != Some("http://www.w3.org/2000/svg") {
        out.push("<svg> needs xmlns='http://www.w3.org/2000/svg', or nothing draws".into());
    }
    if root.attribute("viewBox").is_none() {
        out.push("give <svg> a viewBox, a width and a height, so it scales".into());
    }
    const DRAWN: &[&str] = &[
        "rect", "circle", "ellipse", "line", "polyline", "polygon", "path", "text", "use", "image",
    ];
    if !(doc.descendants()).any(|n| n.is_element() && DRAWN.contains(&n.tag_name().name())) {
        out.push("no shape in it".into());
    }
    for n in doc.descendants().filter(|n| n.is_element()) {
        let Some(points) = n.attribute("points") else {
            continue;
        };
        let numbers: Vec<_> = points
            .split(|c: char| c == ',' || c.is_whitespace())
            .filter(|x| !x.is_empty())
            .collect();
        if numbers.len() % 2 == 1 || numbers.iter().any(|x| x.parse::<f64>().is_err()) {
            out.push("a list of points isn't pairs of numbers: write whole numbers as x,y".into());
            break;
        }
    }
    out
}

/// The text with its `%xx` read, and whether a % stands for itself.
fn decoded(s: &str) -> (String, bool) {
    let b = s.as_bytes();
    let (mut out, mut bare, mut i) = (Vec::with_capacity(b.len()), false, 0);
    let hex = |c: Option<&u8>| c.and_then(|c| (*c as char).to_digit(16));
    while i < b.len() {
        if b[i] == b'%' {
            if let (Some(h), Some(l)) = (hex(b.get(i + 1)), hex(b.get(i + 2))) {
                out.push((h * 16 + l) as u8);
                i += 3;
                continue;
            }
            bare = true;
        }
        out.push(b[i]);
        i += 1;
    }
    (String::from_utf8_lossy(&out).into_owned(), bare)
}

#[cfg(test)]
mod tests {
    use super::*;

    const HEAD: &str =
        "data:image/svg+xml;utf8,<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 10 10'>";

    #[test]
    fn a_picture_that_draws_has_no_problems() {
        for body in [
            "<rect width='4' height='2' fill='%23107C41'/></svg>",
            "<polyline points='0,1 2,3 4,5'/></svg>",
            "<text y='8'>Tea &amp; cake 40%25 Ærø</text></svg>",
        ] {
            assert_eq!(problems(&format!("{HEAD}{body}")), Vec::<String>::new());
        }
        assert!(problems("data:image/png;base64,iVBORw0KGgo=").is_empty());
    }

    #[test]
    fn each_problem_is_named_and_nothing_of_the_text_is_repeated() {
        let plain = "data:image/svg+xml;utf8,<svg viewBox='0 0 1 1'><rect/></svg>";
        for (text, says) in [
            (format!("{HEAD}<text>Ada & Bea</text></svg>"), "&amp;"),
            (format!("{HEAD}<rect width='4'></svg>"), "well-formed"),
            (format!("{HEAD}<rect fill='#107C41'/></svg>"), "%23"),
            (format!("{HEAD}<text>40%</text></svg>"), "%25"),
            (format!("{HEAD}</svg>"), "no shape"),
            (
                format!("{HEAD}<polyline points='1,5,2,5,3'/></svg>"),
                "whole numbers",
            ),
            (plain.into(), "xmlns"),
            ("https://example.com/ada.png".into(), "web address"),
            ("Ada; Bea; Cy".into(), "doesn't start with"),
        ] {
            let said = problems(&text).join("; ");
            assert!(said.contains(says), "{text}: {said}");
            assert!(!said.contains("Ada") && !said.contains("ada"), "{said}");
        }
    }
}
