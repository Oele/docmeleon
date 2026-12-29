//! What marks for numbers of pages, dates and commands come to.

use docmeleon_text::{FieldKind, NumberKind};

use crate::codes::{number, plain};

/// The number of a page, as a mark has it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct PageMark<'a> {
    pub(crate) kind: NumberKind,
    /// The number that a page has, and which one it is. Pages before that show none.
    pub(crate) start: Option<(u32, u32)>,
    /// What stands before the number.
    pub(crate) before: &'a [u8],
}

impl<'a> PageMark<'a> {
    /// Takes the mark, without the letter that says what it is.
    pub(crate) fn of(mark: &'a [u8]) -> PageMark<'a> {
        let kind = match mark.first() {
            Some(b'I') => NumberKind::UpperRoman,
            Some(b'i') => NumberKind::LowerRoman,
            Some(b'A') => NumberKind::UpperLetter,
            Some(b'a') => NumberKind::LowerLetter,
            _ => NumberKind::Decimal,
        };
        let mut parts = mark.get(1..).unwrap_or_default().splitn(3, |&byte| byte == b',');
        let mut next = || parts.next().unwrap_or_default();
        // From which page on it is shown, and its number there. Without a number it is that of the page itself.
        let (page, first) = (number(next()), number(next()));
        const NONE: i64 = 9999;
        let is_start = (1..NONE).contains(&first) && (0..NONE).contains(&page);
        let page = page.max(1);
        PageMark { kind, start: is_start.then_some((first as u32, page as u32)), before: next() }
    }
}

/// The field for the number of a page where its section does not say what it looks like.
pub(crate) fn page_number(kind: NumberKind) -> FieldKind {
    let look = match kind {
        NumberKind::UpperRoman => "ROMAN",
        NumberKind::LowerRoman => "roman",
        NumberKind::UpperLetter => "ALPHABETIC",
        NumberKind::LowerLetter => "alphabetic",
        _ => return FieldKind::PageNumber,
    };
    FieldKind::Word(format!("PAGE \\* {look}"))
}

/// A date in one of the program's styles, which have letters: today's, or that of the last change or of the first day.
pub(crate) fn date(what: &str, style: u8) -> FieldKind {
    let look = match style {
        b'a' => "M/d/yy",
        b'b' => "MMMM d, yyyy",
        b'B' => "MMMM d, yyyy",
        b'c' => "d MMMM yyyy",
        b'C' => "d MMMM yyyy",
        b'd' => "dddd, MMMM d, yyyy",
        b'D' => "dddd, MMMM d, yyyy",
        b'e' => "MMMM d",
        b'E' => "MMMM d",
        b'f' => "dddd, MMMM d",
        b'F' => "dddd, MMMM d",
        b'g' => "M/d",
        b'h' => "M/d/yyyy",
        b'i' => "d. MMMM",
        b'I' => "d. MMMM",
        b'j' => "d. MMMM yyyy",
        b'J' => "d. MMMM yyyy",
        b'k' => "yyyy MMMM d",
        b'K' => "yyyy MMMM d",
        b'l' | b'L' => "MMMM, yyyy",
        _ => return if what == "DATE" { FieldKind::Date } else { FieldKind::Word(what.into()) },
    };
    let capitals = if style.is_ascii_uppercase() { " \\* Upper" } else { "" };
    FieldKind::Word(format!("{what} \\@ \"{look}\"{capitals}"))
}

/// What a command of the program is in the words of others, if they have it, for a text in this set of characters.
pub(crate) fn command(kind: i64, count: i64, command: &str) -> Option<(FieldKind, Option<String>)> {
    let (name, rest) = command.trim().split_once(' ').unwrap_or((command.trim(), ""));
    let is = |known: &str| name.eq_ignore_ascii_case(known);
    let word = |field: String| Some((FieldKind::Word(field), None));
    match kind {
        3 if is("NumPages") => Some((FieldKind::PageCount, None)),
        3 if is("NumWords") => word("NUMWORDS".into()),
        3 if is("NumChars") => word("NUMCHARS".into()),
        3 if is("NumEdits") => word("REVNUM".into()),
        // Its number is not in the text, but in the mark.
        4 if is("Seq") => {
            let shown = (count & 0x7fff).to_string();
            let name: String = rest.chars().take_while(|c| c.is_alphanumeric() || *c == '_').collect();
            let field = FieldKind::Word(format!("SEQ {}", if name.is_empty() { "list" } else { &name }));
            Some((field, Some(shown)))
        }
        8 if is("Index") => {
            let words = quoted(rest);
            (!words.is_empty()).then(|| {
                let parts: Vec<_> = words.iter().take(3).map(|part| escaped(part, true)).collect();
                (FieldKind::Word(format!("XE \"{}\"", parts.join(":"))), None)
            })
        }
        11 if is("TOC") => {
            let level = rest.trim_start().chars().next().and_then(|c| c.to_digit(10)).filter(|&n| n > 0);
            let words = quoted(rest);
            let words = words.first()?;
            word(format!("TC \"{}\" \\l {}", escaped(words, false), level.unwrap_or(1)))
        }
        12 if is("MergeField") => merge(rest),
        _ => None,
    }
}

/// A field that another document fills in.
pub(crate) fn merge(name: &str) -> Option<(FieldKind, Option<String>)> {
    let name = name.trim().trim_matches('"');
    let is_word = name.chars().all(|c| c.is_alphanumeric() || c == '_');
    (!name.is_empty()).then(|| {
        let field = if is_word { name.to_owned() } else { format!("\"{}\"", escaped(name, false)) };
        (FieldKind::Word(format!("MERGEFIELD {field}")), None)
    })
}

/// The parts of a command that are between quotes.
fn quoted(text: &str) -> Vec<&str> {
    text.split('"').skip(1).step_by(2).filter(|part| !part.is_empty()).collect()
}

/// Words as they stand between quotes in a field.
fn escaped(words: &str, has_levels: bool) -> String {
    let mut out = String::with_capacity(words.len());
    for c in words.chars() {
        if matches!(c, '"' | '\\') || has_levels && c == ':' {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

/// Which line of the document's information a mark shows: a letter for how, and two bytes with its number.
pub(crate) fn information(mark: &[u8]) -> Option<u16> {
    match plain(mark.get(1..)?)[..] {
        [low, high] => Some(u16::from_le_bytes([low, high])),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_of_pages() {
        let mark = |mark| {
            let found = PageMark::of(mark);
            (found.kind, found.start, found.before)
        };
        assert_eq!(mark(b"10,0,"), (NumberKind::Decimal, None, &b""[..]));
        assert_eq!(mark(b"12,1,Page "), (NumberKind::Decimal, Some((1, 2)), &b"Page "[..]));
        assert_eq!(mark(b"i3,3,a, b"), (NumberKind::LowerRoman, Some((3, 3)), &b"a, b"[..]));
        assert_eq!(mark(b"10,15,"), (NumberKind::Decimal, Some((15, 1)), &b""[..]));
        assert_eq!(mark(b"19999,0,3-"), (NumberKind::Decimal, None, &b"3-"[..]));
        assert_eq!(page_number(NumberKind::LowerRoman), FieldKind::Word("PAGE \\* roman".into()));
    }

    #[test]
    fn commands_of_the_program() {
        let shown = |kind, count, text| match command(kind, count, text) {
            Some((FieldKind::Word(field), None)) => field,
            Some((FieldKind::Word(field), Some(shown))) => field + "=" + &shown,
            other => format!("{other:?}"),
        };
        assert_eq!(shown(8, 1, "Index \"a:b\"#\"the \\\" #"), "XE \"a\\:b:the \\\\\"");
        assert_eq!(shown(11, 0, "TOC 2 \"Benefits\""), "TC \"Benefits\" \\l 2");
        assert_eq!(shown(4, -32766, "Seq figure"), "SEQ figure=2");
        assert_eq!(shown(12, 0, "MergeField FIRST NAME"), "MERGEFIELD \"FIRST NAME\"");
        assert_eq!(shown(3, 0, "if a else b endif"), "None");
        assert_eq!(command(3, 0, "NumPages"), Some((FieldKind::PageCount, None)));
        assert_eq!(date("DATE", b'B'), FieldKind::Word("DATE \\@ \"MMMM d, yyyy\" \\* Upper".into()));
        assert_eq!(information(b"c<*!><* >"), Some(1));
    }
}
