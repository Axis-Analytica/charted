//! Cuts SQL into words, names, strings and symbols, with the line each is on. It knows
//! the quoting and comments of PostgreSQL, SQL Server, MySQL and Snowflake, and nothing of
//! their grammar.

#[derive(Debug, Clone, PartialEq)]
pub enum Tok {
    /// A bare word: a keyword or a name.
    Word(String),
    /// A quoted name: "a", `a` or [a].
    Name(String),
    Text(String),
    Number(String),
    /// `[]` or `[3]`: a PostgreSQL array.
    Array,
    Sym(char),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Token {
    pub tok: Tok,
    pub line: u32,
    /// The first on its line.
    pub first: bool,
}

impl Token {
    pub fn is(&self, word: &str) -> bool {
        matches!(&self.tok, Tok::Word(w) if w.eq_ignore_ascii_case(word))
    }

    pub fn is_any(&self, words: &[&str]) -> bool {
        words.iter().any(|w| self.is(w))
    }

    pub fn sym(&self, c: char) -> bool {
        self.tok == Tok::Sym(c)
    }

    /// The name it can be.
    pub fn name(&self) -> Option<&str> {
        match &self.tok {
            Tok::Word(w) | Tok::Name(w) => Some(w),
            _ => None,
        }
    }

    /// For a message.
    pub fn shown(&self) -> String {
        match &self.tok {
            Tok::Word(w) | Tok::Name(w) | Tok::Number(w) => w.clone(),
            Tok::Text(t) => format!("'{t}'"),
            Tok::Array => "[]".into(),
            Tok::Sym(c) => c.to_string(),
        }
    }
}

#[derive(Debug, Default)]
pub struct Tokens {
    pub list: Vec<Token>,
    /// The `--` comments that follow something on their line, by line.
    pub notes: Vec<(u32, String)>,
    /// The line of a quote or comment that is never closed: reading stopped there.
    pub open: Option<u32>,
}

struct Reader<'a> {
    chars: std::iter::Peekable<std::str::Chars<'a>>,
    line: u32,
}

impl Reader<'_> {
    fn next(&mut self) -> Option<char> {
        let c = self.chars.next();
        if c == Some('\n') {
            self.line += 1;
        }
        c
    }

    fn peek(&mut self) -> Option<char> {
        self.chars.peek().copied()
    }

    fn second(&self) -> Option<char> {
        self.chars.clone().nth(1)
    }

    fn take(&mut self, c: char) -> bool {
        let there = self.peek() == Some(c);
        if there {
            self.next();
        }
        there
    }

    /// The rest of a quoted piece up to `end`, which is written twice to stand for itself.
    fn quoted(&mut self, end: char, backslash: bool) -> Option<String> {
        let mut s = String::new();
        loop {
            match self.next()? {
                c if c == end => {
                    if !self.take(end) {
                        return Some(s);
                    }
                    s.push(end);
                }
                '\\' if backslash => s.push(self.next()?),
                c => s.push(c),
            }
        }
    }

    /// A comment after its `/*`; they nest.
    fn comment(&mut self) -> Option<()> {
        let mut depth = 1;
        while depth > 0 {
            match self.next()? {
                '*' if self.take('/') => depth -= 1,
                '/' if self.take('*') => depth += 1,
                _ => {}
            }
        }
        Some(())
    }

    /// `$tag$ … $tag$` after its first `$`; none when it isn't one.
    fn dollar(&mut self) -> Option<Option<String>> {
        let mut ahead = self.chars.clone();
        let mut tag = String::from("$");
        loop {
            match ahead.next() {
                Some('$') => break,
                Some(c) if c.is_alphanumeric() || c == '_' => tag.push(c),
                _ => return None,
            }
        }
        tag.push('$');
        for _ in 1..tag.chars().count() {
            self.next();
        }
        let mut s = String::new();
        loop {
            let Some(c) = self.next() else {
                return Some(None);
            };
            s.push(c);
            if c == '$' && s.ends_with(&tag) {
                s.truncate(s.len() - tag.len());
                return Some(Some(s));
            }
        }
    }
}

fn in_word(c: char) -> bool {
    c.is_alphanumeric() || matches!(c, '_' | '$' | '#' | '@')
}

pub fn tokens(text: &str) -> Tokens {
    let mut out = Tokens::default();
    // Only MySQL quotes names with backticks; it alone escapes with a backslash and
    // starts comments with "#".
    let mysql = text.contains('`');
    let mut r = Reader {
        chars: text.chars().peekable(),
        line: 1,
    };
    let mut last = 0;
    while let Some(c) = r.peek() {
        let line = r.line;
        if c.is_whitespace() {
            r.next();
            continue;
        }
        if c == '-' && r.second() == Some('-') || c == '#' && mysql {
            let mut note = String::new();
            while let Some(c) = r.peek().filter(|c| *c != '\n') {
                note.push(c);
                r.next();
            }
            if line == last {
                out.notes
                    .push((line, note.trim_start_matches(['-', '#']).trim().into()));
            }
            continue;
        }
        r.next();
        let tok = match c {
            '/' if r.take('*') => match r.comment() {
                Some(()) => continue,
                None => None,
            },
            '\'' => r.quoted('\'', mysql).map(Tok::Text),
            '"' | '`' => r.quoted(c, false).map(Tok::Name),
            '[' => r.quoted(']', false).map(|s| {
                if s.chars().all(|c| c.is_ascii_digit()) {
                    Tok::Array
                } else {
                    Tok::Name(s)
                }
            }),
            '$' if matches!(r.dollar_start(), Some(true)) => match r.dollar() {
                Some(t) => t.map(Tok::Text),
                None => Some(Tok::Sym('$')),
            },
            c if in_word(c) => {
                let mut s = String::from(c);
                let mut number = c.is_ascii_digit();
                while let Some(n) = r.peek() {
                    let point =
                        number && n == '.' && r.second().is_some_and(|x| x.is_ascii_digit());
                    if !in_word(n) && !point {
                        break;
                    }
                    number &= n.is_ascii_digit() || n == '.';
                    s.push(n);
                    r.next();
                }
                // N'text', E'text' and the like are text with a prefix.
                if s.len() == 1 && r.peek() == Some('\'') && "nNeEbBxX".contains(&s) {
                    r.next();
                    r.quoted('\'', mysql || s.eq_ignore_ascii_case("e"))
                        .map(Tok::Text)
                } else if number {
                    Some(Tok::Number(s))
                } else {
                    Some(Tok::Word(s))
                }
            }
            c => Some(Tok::Sym(c)),
        };
        let Some(tok) = tok else {
            out.open = Some(line);
            break;
        };
        out.list.push(Token {
            tok,
            line,
            first: line != last,
        });
        last = r.line;
    }
    out
}

impl Reader<'_> {
    /// Whether what follows a `$` can start a dollar quote (`$$` or `$tag$`).
    fn dollar_start(&mut self) -> Option<bool> {
        self.peek()
            .map(|c| c == '$' || c.is_alphabetic() || c == '_')
    }
}
