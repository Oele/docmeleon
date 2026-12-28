//! Word's fields by their instructions, which RTF, .doc and .docx have in the same words.

use docmeleon_core::Length;

use crate::FieldKind;

/// Says that a new result looks like the old one.
const SAME_LOOKS: &str = "\\* MERGEFORMAT";

impl FieldKind {
    /// The field with this instruction of Word's. One that says more than the model has a place for stays
    /// [`FieldKind::Word`].
    pub fn of_word(instruction: &str) -> FieldKind {
        let instruction = instruction.trim();
        let (name, rest) = instruction.split_once(char::is_whitespace).unwrap_or((instruction, ""));
        let rest = rest.replace(SAME_LOOKS, "");
        let rest = rest.trim();
        let is = |own: &str| name.eq_ignore_ascii_case(own);
        let quoted = |text: &str| text.strip_prefix('"').and_then(|t| t.strip_suffix('"')).map(str::to_owned);
        if is("HYPERLINK") {
            let anchor = rest.strip_prefix("\\l ").and_then(|rest| quoted(rest.trim()));
            let anchor = anchor.filter(|to| !to.contains('"')).map(|to| format!("#{to}"));
            let address = || quoted(rest).filter(|to| !to.contains('"') && !to.starts_with('#'));
            if let Some(to) = anchor.or_else(address) {
                return FieldKind::Link(to);
            }
        }
        match () {
            () if !rest.is_empty() => {}
            () if is("PAGE") => return FieldKind::PageNumber,
            () if is("NUMPAGES") => return FieldKind::PageCount,
            () if is("SECTION") => return FieldKind::SectionNumber,
            () if is("DATE") => return FieldKind::Date,
            () if is("TIME") => return FieldKind::Time,
            () => {}
        }
        FieldKind::Word(instruction.to_owned())
    }

    /// Whether it is the number of the page, also if it says what kind of number, as `PAGE \\* ROMAN` does.
    pub fn is_page_number(&self) -> bool {
        match self {
            FieldKind::PageNumber => true,
            FieldKind::Word(instruction) => {
                instruction.split_whitespace().next().is_some_and(|name| name.eq_ignore_ascii_case("PAGE"))
            }
            _ => false,
        }
    }

    /// The instruction for this field in Word.
    pub fn to_word(&self) -> String {
        match self {
            FieldKind::PageNumber => "PAGE".to_owned(),
            FieldKind::PageCount => "NUMPAGES".to_owned(),
            FieldKind::SectionNumber => "SECTION".to_owned(),
            FieldKind::Date => "DATE".to_owned(),
            FieldKind::Time => "TIME".to_owned(),
            FieldKind::Link(to) => {
                let to = to.replace('"', "%22");
                match to.strip_prefix('#') {
                    Some(place) => format!("HYPERLINK \\l \"{place}\""),
                    None => format!("HYPERLINK \"{to}\""),
                }
            }
            FieldKind::Word(instruction) => instruction.clone(),
        }
    }
}

/// A `SYMBOL` field of Word's: one character of a font. Word gives it no result, and shows the character.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Symbol {
    /// The character.
    pub code: u32,
    /// The code is Unicode, and not one of the font's own character set.
    pub is_unicode: bool,
    /// The font, if it says one.
    pub font: Option<String>,
    /// The size, if it says one.
    pub size: Option<Length>,
}

impl Symbol {
    /// What an instruction says, if it is that of such a field.
    pub fn of(instruction: &str) -> Option<Symbol> {
        // What is between quotes is one word.
        let mut words = Vec::new();
        for (i, part) in instruction.split('"').enumerate() {
            if i % 2 == 1 { words.push(part) } else { words.extend(part.split_whitespace()) }
        }
        let mut words = words.into_iter();
        words.next().filter(|name| name.eq_ignore_ascii_case("SYMBOL"))?;
        let code = words.next()?;
        let code = match code.strip_prefix("0x").or_else(|| code.strip_prefix("0X")) {
            Some(digits) => u32::from_str_radix(digits, 16).ok()?,
            None => code.parse().ok()?,
        };
        let mut symbol = Symbol { code, is_unicode: code > 0xff, ..Symbol::default() };
        while let Some(word) = words.next() {
            match word {
                "\\f" => symbol.font = words.next().map(str::to_owned),
                "\\s" => {
                    let points = words.next().and_then(|n| n.parse().ok()).filter(|n| (1..=1638).contains(n));
                    symbol.size = points.map(Length::points);
                }
                "\\u" => symbol.is_unicode = true,
                // Shift-JIS, which no file that we have uses.
                "\\j" => return None,
                _ => {}
            }
        }
        Some(symbol)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fields_by_their_instruction() {
        for (instruction, kind) in [
            (" PAGE ", FieldKind::PageNumber),
            ("page  \\* MERGEFORMAT", FieldKind::PageNumber),
            ("NUMPAGES", FieldKind::PageCount),
            ("HYPERLINK \"http://a.b/c?d\"", FieldKind::Link("http://a.b/c?d".into())),
            ("HYPERLINK \\l \"here\"", FieldKind::Link("#here".into())),
            ("DATE \\@ \"d MMM\"", FieldKind::Word("DATE \\@ \"d MMM\"".into())),
            ("HYPERLINK \"a\" \\o \"b\"", FieldKind::Word("HYPERLINK \"a\" \\o \"b\"".into())),
            ("", FieldKind::Word(String::new())),
        ] {
            assert_eq!(FieldKind::of_word(instruction), kind, "{instruction}");
            assert_eq!(FieldKind::of_word(&kind.to_word()), kind, "{instruction}");
        }
        assert!(FieldKind::of_word("page \\* arabic").is_page_number());
        assert!(!FieldKind::of_word("PAGEREF a").is_page_number() && !FieldKind::PageCount.is_page_number());
    }

    #[test]
    fn symbols() {
        let symbol = Symbol::of("SYMBOL 183 \\f \"Symbol\" \\s 10 \\h").unwrap();
        assert_eq!((symbol.code, symbol.is_unicode, symbol.font.as_deref()), (183, false, Some("Symbol")));
        assert_eq!(symbol.size, Some(Length::points(10)));
        assert!(Symbol::of("symbol 0x2022").unwrap().is_unicode);
        assert_eq!((Symbol::of("SYMBOL"), Symbol::of("PAGE 3")), (None, None));
    }
}
