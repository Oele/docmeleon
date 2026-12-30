//! Fields: what the text in one says that it shows.
//!
//! A field has a method and a value. The method is text: `date -format "Mmm dd, yyyy" 4 -readEval`. The value is what it showed last.

use docmeleon_text::FieldKind;

/// What is to be done with a field.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Method {
    /// Its value says all.
    Plain,
    /// The same, but the document does not know any more where that came from.
    Frozen,
    /// It shows something that a program can work out again.
    Live(FieldKind),
    /// It goes to a place in this document, or in the file or the address behind it.
    Link { target: String, file: String },
    /// A place with a name.
    Target(String),
    /// The number of a note, or the sign for it.
    Note { has_mark: bool },
    /// In a note: its number.
    NoteNumber,
    /// Words for the index.
    Index(String),
    /// A place where a word may be parted.
    SoftHyphen,
    /// Nothing that shows.
    Empty,
}

/// The words of a method; the second value is whether a word stood between quotes.
fn words(method: &str) -> Vec<(String, bool)> {
    let mut words = Vec::new();
    let mut rest = method.chars().peekable();
    while let Some(c) = rest.next() {
        if c.is_whitespace() {
            continue;
        }
        let is_quoted = c == '"';
        let mut word = String::new();
        if !is_quoted {
            word.push(c);
        }
        while let Some(&c) = rest.peek() {
            if !is_quoted && (c.is_whitespace() || c == '"') {
                break;
            }
            rest.next();
            match c {
                '"' => break,
                '\\' if is_quoted => word.extend(rest.next()),
                _ => word.push(c),
            }
        }
        words.push((word, is_quoted));
    }
    words
}

impl Method {
    /// What a field with this method is.
    pub(crate) fn of(method: &str) -> Method {
        let words = words(method);
        let Some((name, _)) = words.first() else { return Method::Plain };
        let has = |flag: &str| words.iter().any(|(word, is_quoted)| !is_quoted && word == flag);
        let after = |flag: &str| {
            let mut pairs = words.windows(2).filter(|pair| !pair[0].1 && pair[0].0 == flag);
            pairs.next().map(|pair| pair[1].0.as_str())
        };
        let first = words.get(1).map(|word| word.0.clone()).unwrap_or_default();
        // A field that is not worked out again by itself keeps its value.
        let is_live = (has("-readEval") || has("-printEval") || has("-saveEval")) && !has("-noEval");
        match name.as_str() {
            "page_number" => Method::Live(FieldKind::PageNumber),
            "page_count" => Method::Live(FieldKind::PageCount),
            "date" | "time" if is_live => {
                let code = words
                    .iter()
                    .skip(1)
                    .find_map(|(word, is_quoted)| word.parse::<usize>().ok().filter(|_| !is_quoted));
                let codes: &[&str] = if name == "date" { &DATES } else { &TIMES };
                let format = after("-format").or_else(|| codes.get(code.unwrap_or(0)).copied());
                Method::Live(match format.and_then(picture) {
                    Some(picture) => FieldKind::Word(format!("{} \\@ \"{picture}\"", name.to_uppercase())),
                    None if name == "date" => FieldKind::Date,
                    None => FieldKind::Time,
                })
            }
            // What stands in the place of a glossary is text of a style, such as a bullet.
            "date" | "time" | "glossary" | "plain" | "xref_source" | "footnote_text" => Method::Plain,
            "footnote" => Method::Note { has_mark: has("-text") || has("-dtext") || has("-stext") },
            "footnote_body" => Method::NoteNumber,
            "index" => Method::Index(first),
            "hyper_target" => Method::Target(first),
            "-" => Method::SoftHyphen,
            "printer_code" => Method::Empty,
            "macro" if first.contains("hyperlink") => {
                let passed: Vec<&str> = words
                    .windows(2)
                    .filter(|pair| !pair[0].1 && pair[0].0 == "-pass")
                    .map(|pair| pair[1].0.as_str())
                    .collect();
                let of = |at: usize| passed.get(at).map(|word| (*word).to_owned()).unwrap_or_default();
                Method::Link { target: of(0), file: of(1) }
            }
            _ => Method::Frozen,
        }
    }
}

/// The ways to show a date and a time that have a number.
const DATES: [&str; 13] = [
    "mm/dd/yy",
    "Mm dd, yyyy",
    "dd.mm.yy",
    "dd Mm yyyy",
    "Mmm dd, yyyy",
    "yyyy-mm-dd",
    "yy-mm-dd",
    "yyyy mm dd",
    "yy mm dd",
    "yyyymmdd",
    "yymmdd",
    "dd/mm/yy",
    "dd.mm.yyyy",
];
const TIMES: [&str; 6] = ["HH:mi:ss", "hh:mi pm", "HH:mi", "hh:mipm", "HH.mi", "HHmi"];

/// The same as Word writes it, if all letters in it are known.
fn picture(format: &str) -> Option<String> {
    const PARTS: [(&str, &str); 13] = [
        ("yyyy", "yyyy"),
        ("yy", "yy"),
        ("Mmm", "MMMM"),
        ("Mm", "MMM"),
        ("mm", "MM"),
        ("mi", "mm"),
        ("dd", "dd"),
        ("HH", "HH"),
        ("hh", "h"),
        ("ss", "ss"),
        ("pm", "am/pm"),
        ("am", "am/pm"),
        ("PM", "AM/PM"),
    ];
    let has_words = format.contains("Mm");
    let mut picture = String::new();
    let mut rest = format;
    while let Some(c) = rest.chars().next() {
        if let Some((part, own)) = PARTS.iter().find(|(part, _)| rest.starts_with(part)) {
            // Beside the name of a month a day has no 0 before it.
            picture += if *own == "dd" && has_words { "d" } else { own };
            rest = &rest[part.len()..];
        } else if c.is_alphanumeric() || matches!(c, '"' | '\'' | '\\') {
            return None;
        } else {
            picture.push(c);
            rest = &rest[c.len_utf8()..];
        }
    }
    (!picture.is_empty()).then_some(picture)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn methods() {
        let word = |text: &str| Method::Live(FieldKind::Word(text.into()));
        for (method, is) in [
            ("page_number", Method::Live(FieldKind::PageNumber)),
            ("page_count -readEval", Method::Live(FieldKind::PageCount)),
            ("date 4 -readEval", word("DATE \\@ \"MMMM d, yyyy\"")),
            ("date -format \"dd.mm.yyyy\" 1 -printEval", word("DATE \\@ \"dd.MM.yyyy\"")),
            ("date -format \"dow dd\" 1 -printEval", Method::Live(FieldKind::Date)),
            ("time 1 -readEval", word("TIME \\@ \"h:mm am/pm\"")),
            ("date 4", Method::Plain),
            ("date 4 -readEval -noEval", Method::Plain),
            ("glossary \"bullet\"", Method::Plain),
            ("series \"heading\" -set 1", Method::Frozen),
            ("footnote", Method::Note { has_mark: false }),
            ("footnote -text \"*\"", Method::Note { has_mark: true }),
            ("footnote_body ", Method::NoteNumber),
            ("index \"a:b\\\"c\" -span", Method::Index("a:b\"c".into())),
            ("hyper_target \"x y\"", Method::Target("x y".into())),
            ("-", Method::SoftHyphen),
            (
                "macro wp_help_hyperlink@ -pass \"A\" -text \"a\"",
                Method::Link { target: "A".into(), file: String::new() },
            ),
            (
                "macro \"wp_hyperlink@\" -pass \"\" -pass \"http://example.org/\"",
                Method::Link { target: String::new(), file: "http://example.org/".into() },
            ),
            ("macro \"other@\" -text \"a\"", Method::Frozen),
            ("", Method::Plain),
        ] {
            assert_eq!(Method::of(method), is, "{method}");
        }
    }
}
