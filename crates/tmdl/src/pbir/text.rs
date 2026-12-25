//! Text boxes: Power BI's paragraphs of styled runs, and charted's markdown.
//!
//! charted's text box has one size, colour, font and alignment, and its text is markdown.
//! What a run has besides (its emphasis, its link, and a size, colour or font that isn't
//! the box's) is written in the text: `[small print]{color=#777777 size=12}`. The UI reads
//! the same marks (`ui/src/kit/Markdown.tsx`); sizes are in pixels there, as the box's is.
use super::format::{ALIGN, font, hex, literal, pixels, property_of_text, round};
use super::look::Look;
use super::*;

/// Most text taken from one text box.
const MAX_BOX: usize = 100_000;

/// The text size of a charted text box that doesn't say (`registry.ts`).
const TEXT_SIZE: f64 = 16.0;

/// How much larger than the box's text its headings are, by level (`report.css`).
const HEADINGS: [f64; 3] = [1.75, 1.4, 1.15];

/// How deep marks are read inside each other.
const DEPTH: usize = 20;

/// A longer line is read as it is, as the UI does: finding where marks end takes time by
/// the square of its length. In UTF-16 units.
const LONGEST: usize = 10_000;

/// What a text box calls the theme's title and label font.
pub(super) const HEADING: &str = "Heading";
pub(super) const BODY: &str = "Body";

/// How a stretch of text looks. A size (in pixels), colour or font is None where it is the
/// box's.
#[derive(Clone, Default, PartialEq)]
struct Style {
    bold: bool,
    italic: bool,
    strike: bool,
    color: Option<String>,
    size: Option<f64>,
    font: Option<String>,
    url: Option<String>,
}

pub(super) fn paragraphs(vis: &Value) -> Option<&Vec<Value>> {
    property_of_text(vis)?.as_array()
}

fn text_runs(p: &Value) -> impl Iterator<Item = &Value> {
    p.get("textRuns")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
}

fn letters(run: &Value) -> usize {
    let text = run.get("value").and_then(Value::as_str).unwrap_or("");
    text.chars().filter(|c| !c.is_whitespace()).count()
}

/// What most of the text has.
fn most<T: PartialEq>(all: impl Iterator<Item = (T, usize)>) -> Option<T> {
    let mut seen: Vec<(T, usize)> = Vec::new();
    for (v, n) in all {
        match seen.iter().position(|(x, _)| *x == v) {
            Some(i) => seen[i].1 += n,
            // Far more styles than a text has: hostile, and slow to count.
            None if seen.len() >= 100 => {}
            None => seen.push((v, n)),
        }
    }
    let top = seen.iter().map(|(_, n)| *n).max()?;
    seen.into_iter().find(|(_, n)| *n == top).map(|(v, _)| v)
}

// --- From Power BI ------------------------------------------------------------------

/// A run's own look.
fn run_style(run: &Value, look: &Look) -> Style {
    let get = |k: &str| run.get("textStyle").and_then(|s| s.get(k));
    let has = |k: &str, want: &[&str]| {
        get(k)
            .and_then(Value::as_str)
            .is_some_and(|v| want.iter().any(|w| v.eq_ignore_ascii_case(w)))
    };
    Style {
        bold: has("fontWeight", &["bold", "700", "800", "900"]),
        italic: has("fontStyle", &["italic"]),
        strike: has("textDecoration", &["line-through"]),
        color: get("color").and_then(|c| look.color(c)),
        size: get("fontSize").and_then(literal).and_then(|s| pixels(&s)),
        font: get("fontFamily").and_then(literal).and_then(|f| {
            let theme = [HEADING, BODY]
                .into_iter()
                .find(|t| t.eq_ignore_ascii_case(f.trim()));
            theme.map(str::to_string).or_else(|| font(&f))
        }),
        // Pasted addresses can end in marks nobody sees, which would undo the link.
        url: run.get("url").and_then(Value::as_str).map(|u| {
            u.chars()
                .filter(|c| !c.is_whitespace() && !c.is_control() && *c != '\u{feff}')
                .collect()
        }),
    }
}

/// A text box's paragraphs as charted's text settings, null for one the text doesn't say.
/// The box has the size, colour, font and alignment of most of its text, and what differs
/// from them is said in the text.
pub(super) fn text_box(ps: &[Value], look: &Look) -> Value {
    let styled = || {
        ps.iter()
            .flat_map(text_runs)
            .map(|r| (run_style(r, look), letters(r)))
            .filter(|(_, n)| *n > 0)
    };
    let size = most(styled().map(|(s, n)| (s.size, n))).flatten();
    let fonts = most(styled().map(|(s, n)| (s.font, n))).flatten();
    let mut color = most(styled().map(|(s, n)| (s.color, n))).flatten();
    // What text without a colour of its own has: the theme's.
    let plain = look.color(&super::format::theme_color(1));
    if plain.is_none() && styled().any(|(s, _)| s.color.is_none()) {
        color = None;
    }
    let of_box = |mut s: Style| {
        let px = |s: Option<f64>| s.unwrap_or(TEXT_SIZE);
        s.size = (px(s.size) != px(size)).then_some(px(s.size));
        let name = |f: &Option<String>| f.clone().unwrap_or_else(|| BODY.into());
        s.font = (name(&s.font) != name(&fonts)).then(|| name(&s.font));
        let own = s
            .color
            .or_else(|| plain.clone().filter(|_| color.is_some()));
        s.color = own.filter(|c| Some(c) != color.as_ref());
        s
    };
    let mut content = String::new();
    for (i, p) in ps.iter().enumerate() {
        if i > 0 {
            content.push('\n');
        }
        // Neighbours that look the same are one stretch: `**a****b**` isn't bold text.
        // Space between them has no look of its own.
        let mut stretches: Vec<(Style, String)> = Vec::new();
        for run in text_runs(p) {
            let Some(text) = run.get("value").and_then(Value::as_str) else {
                continue;
            };
            let style = of_box(run_style(run, look));
            match stretches.last_mut() {
                Some((s, t)) if *s == style || letters(run) == 0 && style.url.is_none() => {
                    t.push_str(text);
                }
                _ => stretches.push((style, text.to_string())),
            }
        }
        push_paragraph(&mut content, &stretches);
        if content.len() > MAX_BOX {
            content = content.chars().take(MAX_BOX).collect();
            break;
        }
    }
    let align = most(ps.iter().map(|p| {
        let count: usize = text_runs(p).map(letters).sum();
        (alignment(p, look), count)
    }))
    .flatten();
    json!({ "content": content, "fontSize": size, "color": color, "fontFamily": fonts, "align": align })
}

fn alignment(p: &Value, look: &Look) -> Option<Value> {
    p.get("horizontalTextAlignment")
        .and_then(|a| ALIGN.read(a, look))
}

/// Whether a text box says something charted's can't: a value from the data, an underline,
/// or paragraphs aligned in several ways.
pub(super) fn loses(ps: &[Value], look: &Look) -> bool {
    let mut aligned = ps
        .iter()
        .filter(|p| text_runs(p).any(|r| letters(r) > 0))
        .map(|p| alignment(p, look).unwrap_or(json!("left")));
    let first = aligned.next();
    let from_data = |r: &Value| r.get("value").is_some_and(Value::is_object);
    let underlined = |r: &Value| {
        let line = r.pointer("/textStyle/textDecoration");
        r.get("url").is_none() && line.and_then(Value::as_str) == Some("underline")
    };
    aligned.any(|a| Some(a) != first)
        || ps
            .iter()
            .flat_map(text_runs)
            .any(|r| from_data(r) || underlined(r))
}

/// Text that must not read as marks. `inside` brackets, their ends are marks too.
fn escaped(text: &str, inside: bool) -> String {
    let brackets = inside || text.contains("](") || text.contains("]{");
    let mut out = String::with_capacity(text.len());
    let mut rest = text.chars().peekable();
    while let Some(c) = rest.next() {
        let mark = match c {
            '*' | '_' | '`' => true,
            '[' | ']' => brackets,
            '~' => rest.peek() == Some(&'~'),
            '\\' => rest.peek().is_none_or(|n| ESCAPED.contains(*n)),
            _ => false,
        };
        if mark {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

/// What a backslash can stand before.
const ESCAPED: &str = "\\`*_~[]()#-";

/// A paragraph's stretches of text as markdown. Those of one size, colour and font are in
/// one pair of brackets, whatever their emphasis.
fn push_paragraph(out: &mut String, stretches: &[(Style, String)]) {
    let mut open: Option<(String, String)> = None;
    let close = |out: &mut String, open: &mut Option<(String, String)>| {
        let Some((look, text)) = open.take() else {
            return;
        };
        if look.is_empty() || text.trim().is_empty() {
            out.push_str(&text);
        } else {
            around(out, &text, |t| format!("[{t}]{{{look}}}"));
        }
    };
    for (style, text) in stretches {
        let look = attributes(style);
        for (i, line) in text.split(['\n', '\u{b}']).enumerate() {
            if i > 0 {
                close(out, &mut open);
                out.push('\n');
            }
            if open.as_ref().is_none_or(|(l, _)| *l != look) {
                close(out, &mut open);
            }
            let (_, inner) = open.get_or_insert_with(|| (look.clone(), String::new()));
            let inside = style.url.is_some() || !look.is_empty();
            around(inner, line.trim_end_matches('\r'), |t| {
                emphasised(escaped(t, inside), style)
            });
        }
    }
    close(out, &mut open);
}

/// Marks go inside a text's own spaces ("**bold** ", not "**bold **").
fn around(out: &mut String, text: &str, marks: impl Fn(&str) -> String) {
    let core = text.trim();
    if core.is_empty() {
        out.push_str(text);
        return;
    }
    let lead = text.len() - text.trim_start().len();
    out.push_str(&text[..lead]);
    out.push_str(&marks(core));
    out.push_str(&text[lead + core.len()..]);
}

/// What a stretch's look is called in the text, empty when it is the box's.
fn attributes(style: &Style) -> String {
    let mut all = Vec::new();
    if let Some(c) = &style.color {
        all.push(format!("color={c}"));
    }
    if let Some(n) = style.size {
        all.push(format!("size={n}"));
    }
    if let Some(f) = &style.font {
        all.push(format!("font=\"{}\"", f.replace('"', "'")));
    }
    all.join(" ")
}

fn emphasised(mut text: String, style: &Style) -> String {
    if style.strike {
        text = format!("~~{text}~~");
    }
    if style.italic {
        text = format!("*{text}*");
    }
    if style.bold {
        text = format!("**{text}**");
    }
    if let Some(u) = &style.url {
        text = format!("[{text}]({u})");
    }
    text
}

// --- To Power BI --------------------------------------------------------------------

/// charted's text settings as Power BI's paragraphs.
pub(super) fn written_paragraphs(text: &Value) -> Option<Value> {
    let content = text.get("content").and_then(Value::as_str)?;
    let get = |k: &str| {
        text.get(k)
            .and_then(Value::as_str)
            .filter(|s| !s.trim().is_empty())
            .map(str::to_string)
    };
    let size = text.get("fontSize").and_then(Value::as_f64);
    let of_box = Style {
        bold: text.get("bold").and_then(Value::as_bool) == Some(true),
        color: get("color").filter(|c| hex(c).is_some()),
        size,
        font: get("fontFamily"),
        ..Style::default()
    };
    let list = content.split('\n').map(|line| {
        let (line, level) = heading(line);
        let mut style = of_box.clone();
        if let Some(level) = level {
            // Power BI has no headings: one is a line of larger bold text.
            style.bold = true;
            style.size = Some(size.unwrap_or(TEXT_SIZE) * HEADINGS[level]);
        }
        let mut runs = vec![];
        inline_runs(line, &style, &mut runs, 0);
        if runs.is_empty() {
            runs.push(run_json("", &style));
        }
        let mut p = json!({ "textRuns": runs });
        if let Some(a) = get("align").filter(|a| *a != "left") {
            p["horizontalTextAlignment"] = json!(a);
        }
        p
    });
    Some(list.collect())
}

/// The least height Power BI shows a text box's text in without a scroll bar, however wide
/// the box: a line of Segoe UI is 4/3 of its size and 17 pixels at the least, and the box
/// keeps 5 pixels free above and below. Measured in the Power BI Service. `size` is that of
/// text that doesn't say, in pixels.
pub(super) fn least_height(text: &Value, size: f64) -> f64 {
    let mut text = text.clone();
    if text.get("fontSize").and_then(Value::as_f64).is_none() {
        text["fontSize"] = json!(size);
    }
    let paragraphs = written_paragraphs(&text).unwrap_or_default();
    let lines = paragraphs.as_array().into_iter().flatten().map(|p| {
        let sizes = text_runs(p).filter_map(|r| r.pointer("/textStyle/fontSize")?.as_str());
        let tallest = sizes.filter_map(pixels).fold(0.0, f64::max);
        (tallest * 4.0 / 3.0).max(17.0)
    });
    lines.sum::<f64>() + 10.0
}

/// A line without the mark of a heading, and its level from 0.
fn heading(line: &str) -> (&str, Option<usize>) {
    match line.split_once(' ') {
        Some((h, rest)) if matches!(h, "#" | "##" | "###") => (rest.trim(), Some(h.len() - 1)),
        _ => (line, None),
    }
}

fn run_json(text: &str, s: &Style) -> Value {
    let mut style = serde_json::Map::new();
    let mut add = |k: &str, v: String| style.insert(k.into(), json!(v));
    if s.bold {
        add("fontWeight", "bold".into());
    }
    if s.italic {
        add("fontStyle", "italic".into());
    }
    if s.strike {
        add("textDecoration", "line-through".into());
    }
    if let Some(f) = &s.font {
        add("fontFamily", f.clone());
    }
    if let Some(c) = &s.color {
        add("color", c.clone());
    }
    if let Some(n) = s.size {
        add("fontSize", format!("{}pt", round(n * 0.75)));
    }
    let mut run = json!({ "value": text });
    if !style.is_empty() {
        run["textStyle"] = Value::Object(style);
    }
    if let Some(u) = &s.url {
        run["url"] = json!(u);
    }
    run
}

/// A line's text runs: the same reading as `parseInline` in `ui/src/kit/Markdown.tsx`.
fn inline_runs(s: &str, st: &Style, out: &mut Vec<Value>, depth: usize) {
    if s.len() > LONGEST && s.encode_utf16().count() > LONGEST {
        out.push(run_json(s, st));
        return;
    }
    let mut text = String::new();
    let flush = |text: &mut String, out: &mut Vec<Value>| {
        if !text.is_empty() {
            out.push(run_json(text, st));
            text.clear();
        }
    };
    let mut i = 0;
    while i < s.len() {
        let rest = &s[i..];
        if let Some(c) = rest.strip_prefix('\\').and_then(|r| r.chars().next())
            && ESCAPED.contains(c)
        {
            text.push(c);
            i += 1 + c.len_utf8();
            continue;
        }
        if let Some(r) = rest.strip_prefix('`')
            && let Some(end) = r.find('`').filter(|e| *e > 0)
        {
            flush(&mut text, out);
            out.push(run_json(&r[..end], st));
            i += end + 2;
            continue;
        }
        if let Some(r) = rest.strip_prefix('[')
            && depth < DEPTH
            && let Some(close) = closing(r)
            && let Some((next, len)) = target(&r[close + 1..], st)
        {
            flush(&mut text, out);
            inline_runs(&r[..close], &next, out, depth + 1);
            i += 1 + close + 1 + len;
            continue;
        }
        let mark = ["**", "__", "~~", "*", "_"]
            .into_iter()
            .find(|m| rest.starts_with(m));
        let word = |c: Option<char>| c.is_some_and(|c| c.is_ascii_alphanumeric() || c == '_');
        if let Some(m) = mark
            && depth < DEPTH
            // _ inside a word (snake_case) isn't emphasis.
            && !(m.starts_with('_') && word(s[..i].chars().next_back()))
            && rest[m.len()..].chars().next().is_some_and(|c| c != ' ')
            && let Some(end) = closer(&rest[m.len()..], m)
        {
            flush(&mut text, out);
            let mut next = st.clone();
            match m {
                "**" | "__" => next.bold = true,
                "~~" => next.strike = true,
                _ => next.italic = true,
            }
            inline_runs(&rest[m.len()..m.len() + end], &next, out, depth + 1);
            i += m.len() * 2 + end;
            continue;
        }
        let c = rest.chars().next().unwrap_or(' ');
        text.push(c);
        i += c.len_utf8();
    }
    flush(&mut text, out);
}

/// A line of a text box as it reads, without its marks.
pub fn plain_text(line: &str) -> String {
    let mut runs = vec![];
    inline_runs(line, &Style::default(), &mut runs, 0);
    runs.iter()
        .filter_map(|r| r.get("value")?.as_str())
        .collect()
}

/// Where the bracket just opened closes, past those inside it.
fn closing(s: &str) -> Option<usize> {
    let (mut open, mut escape) = (0, false);
    for (i, c) in s.char_indices() {
        match c {
            _ if escape => escape = false,
            '\\' => escape = true,
            '[' => open += 1,
            ']' if open == 0 => return Some(i),
            ']' => open -= 1,
            _ => {}
        }
    }
    None
}

/// What follows a bracket: the address of a link, or a style. Gives the text's look and how
/// long that was.
fn target(s: &str, st: &Style) -> Option<(Style, usize)> {
    let mut next = st.clone();
    if let Some(r) = s.strip_prefix('(') {
        let end = r.find(')').filter(|e| *e > 0)?;
        let url = &r[..end];
        if url.contains(char::is_whitespace) {
            return None;
        }
        next.url = Some(url.into());
        return Some((next, end + 2));
    }
    let r = s.strip_prefix('{')?;
    let end = r.find('}')?;
    let mut rest = &r[..end];
    loop {
        let (name, value) = rest.split_once('=')?;
        let value = match value.strip_prefix('"') {
            Some(v) => {
                let (v, after) = v.split_once('"')?;
                rest = after;
                v
            }
            None => {
                let (v, after) = value.split_at(value.find(' ').unwrap_or(value.len()));
                rest = after;
                v
            }
        };
        match name {
            "color" => next.color = Some(hex(value)?.into()),
            "size" => next.size = Some(size_of(value)?),
            "font" => next.font = Some(value.into()).filter(|f: &String| !f.is_empty()),
            _ => return None,
        }
        if rest.is_empty() {
            return Some((next, end + 2));
        }
        rest = rest.strip_prefix(' ')?;
    }
}

fn size_of(s: &str) -> Option<f64> {
    let digits = !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit() || b == b'.');
    let n = s.parse::<f64>().ok().filter(|_| digits)?;
    (n > 0.0).then(|| n.clamp(4.0, 400.0))
}

/// The end of an emphasis run: the marker again, not after a space, and (for a single * or
/// _) not the start of a double one.
fn closer(s: &str, open: &str) -> Option<usize> {
    let b = s.as_bytes();
    let one = open.as_bytes()[0];
    let mut i = 0;
    while i < b.len() {
        match b[i] {
            b'\\' => {
                i += 2;
                continue;
            }
            b'`' => {
                if let Some(end) = s[i + 1..].find('`') {
                    i += end + 2;
                    continue;
                }
            }
            _ => {}
        }
        let next = b.get(i + open.len()).copied();
        if !b[i..].starts_with(open.as_bytes()) || i == 0 || b[i - 1] == b' ' {
            i += 1;
        } else if next == Some(one) {
            // "***": a double marker closes on the last two, after the single one inside.
            i += if open.len() == 2 { 1 } else { 2 };
        } else if open == "_" && next.is_some_and(|c| c.is_ascii_alphanumeric()) {
            i += 1;
        } else {
            return Some(i);
        }
    }
    None
}
