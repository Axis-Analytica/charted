//! What names are made of: `OrderDateKey`, `order_date_key` and `ORDER DATE KEY` are the
//! same three words.

/// The words of a name, in lower case.
pub fn split(name: &str) -> Vec<String> {
    let chars: Vec<char> = name.chars().collect();
    let mut out: Vec<String> = Vec::new();
    let mut word = String::new();
    for (i, c) in chars.iter().enumerate() {
        if !c.is_alphanumeric() {
            out.extend((!word.is_empty()).then(|| std::mem::take(&mut word)));
            continue;
        }
        let before = i.checked_sub(1).map(|p| chars[p]);
        let after = chars.get(i + 1);
        // orderDate, HTTPDate, Line2.
        let starts = c.is_uppercase()
            && (before.is_some_and(|b| b.is_lowercase() || b.is_numeric())
                || before.is_some_and(char::is_uppercase)
                    && after.is_some_and(|a| a.is_lowercase()));
        if starts && !word.is_empty() {
            out.push(std::mem::take(&mut word));
        }
        word.extend(c.to_lowercase());
    }
    out.extend((!word.is_empty()).then_some(word));
    // CUSTOMERID, orderdate: run together, but for a word that ends names.
    if let [one] = out.as_slice()
        && let Some((a, b)) = run_together(one)
    {
        return vec![a, b];
    }
    out
}

fn run_together(word: &str) -> Option<(String, String)> {
    const ENDS: &[&str] = &[
        "date", "name", "key", "code", "number", "amount", "price", "time", "id", "qty",
    ];
    const WHOLE: &[&str] = &[
        "paid",
        "valid",
        "invalid",
        "grid",
        "void",
        "avoid",
        "candidate",
        "update",
        "hybrid",
        "turkey",
        "monkey",
        "hockey",
        "jockey",
        "surname",
        "username",
        "nickname",
        "postcode",
        "zipcode",
        "barcode",
        "prepaid",
        "unpaid",
        "android",
        "liquid",
        "rapid",
        "solid",
        "covid",
        "validate",
        "mandate",
        "consolidate",
        "daytime",
        "overtime",
        "downtime",
        "uptime",
        "lifetime",
        "runtime",
        "sometime",
        "decode",
        "encode",
    ];
    if WHOLE.contains(&word) {
        return None;
    }
    ENDS.iter()
        .find(|e| word.len() >= e.len() + 3 && word.ends_with(**e))
        .map(|e| (word[..word.len() - e.len()].to_string(), e.to_string()))
}

/// One of them: customers, categories, boxes.
pub fn singular(word: &str) -> String {
    let cut = |n: usize| word[..word.len() - n].to_string();
    if word.len() < 4 || !word.is_ascii() {
        word.to_string()
    } else if word == "people" {
        "person".into()
    } else if word.ends_with("ies") {
        cut(3) + "y"
    } else if ["sses", "ches", "shes", "xes"]
        .iter()
        .any(|e| word.ends_with(e))
    {
        cut(2)
    } else if word.ends_with('s') && !["ss", "us", "is"].iter().any(|e| word.ends_with(e)) {
        cut(1)
    } else {
        word.to_string()
    }
}

/// What a table is about: its words, singular, without the usual prefixes.
pub fn about(table: &str) -> Vec<String> {
    const DROP: &[&str] = &[
        "dim",
        "fact",
        "facts",
        "tbl",
        "table",
        "d",
        "f",
        "stg",
        "vw",
        "t",
        "dimension",
        "dbo",
        "public",
    ];
    // `sales.orders` where two schemas have the table.
    let name = table.rsplit('.').next().unwrap_or(table);
    let words = split(name);
    let mut kept: Vec<String> = (words.iter())
        .filter(|w| !DROP.contains(&w.as_str()))
        .map(|w| singular(w))
        .collect();
    if kept.is_empty() {
        kept = words;
    }
    kept
}
