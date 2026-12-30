//! The statements of a file: `<`, a name, items and `>`. An item is a text between quotes or a word, and both can have values behind
//! colons: `<P "Standard" leftIndent:1500 lT:2750 bold >`.
//!
//! Lines are short. One that ends with `\` goes on behind the first space of the next one, also in the middle of a word.

use docmeleon_core::{Budget, Error};
use docmeleon_packing::charset;

/// What a statement is, by its name. Many have a short name too.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Kind {
    Globals,
    Color,
    Style,
    Series,
    StartGlossary,
    EndGlossary,
    StartFlow,
    EndFlow,
    StartBand,
    EndBand,
    StartNote,
    EndNote,
    Text,
    Paragraph,
    RowStart,
    CellEnd,
    Section,
    PageBreak,
    ColumnBreak,
    StartField,
    FieldValue,
    EndField,
    Marker,
    Picture,
    Equation,
    Object,
    Variable,
    Other,
}

/// A statement.
#[derive(Clone, Debug)]
pub(crate) struct Statement {
    pub(crate) kind: Kind,
    /// Where it begins in the file.
    pub(crate) place: usize,
    pub(crate) items: Vec<Item>,
}

/// An item of a statement.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Item {
    /// The word, or what stands between the quotes.
    pub(crate) word: String,
    pub(crate) is_text: bool,
    /// What stands behind colons.
    pub(crate) values: Vec<String>,
}

impl Item {
    /// The first value as a number.
    pub(crate) fn number(&self) -> Option<i32> {
        number(self.values.first()?)
    }
}

/// A number, of which what is behind the point does not count.
pub(crate) fn number(text: &str) -> Option<i32> {
    let number: f64 = text.trim().parse().ok()?;
    (number.abs() < 1e6).then_some(number as i32)
}

impl Statement {
    /// The first text between quotes: the name that most statements have.
    pub(crate) fn text(&self) -> Option<&str> {
        self.items.iter().find(|item| item.is_text).map(|item| item.word.as_str())
    }

    /// The item with this word.
    pub(crate) fn item(&self, word: &str) -> Option<&Item> {
        self.items.iter().find(|item| !item.is_text && item.word == word)
    }

    /// The text that comes right behind this word.
    pub(crate) fn text_after(&self, word: &str) -> Option<&str> {
        let at = self.items.iter().position(|item| !item.is_text && item.word == word)?;
        self.items.get(at + 1).filter(|item| item.is_text).map(|item| item.word.as_str())
    }
}

/// All statements of a file, and where it is damaged, if it is.
pub(crate) fn statements(data: &[u8], budget: &mut Budget) -> Result<(Vec<Statement>, Option<usize>), Error> {
    budget.work(data.len())?;
    let mut cursor = Cursor { data, at: 0, broken: None };
    let mut all = Vec::new();
    let mut is_ended = false;
    cursor.skip_line();
    while let Some(byte) = cursor.peek() {
        match byte {
            b'<' => {}
            // `*END` is the last line, others with a star are remarks and links.
            b'*' => {
                is_ended |= cursor.data[cursor.at..].starts_with(b"*END");
                cursor.skip_line();
                continue;
            }
            _ => {
                if !byte.is_ascii_whitespace() {
                    cursor.break_at();
                }
                cursor.at += 1;
                continue;
            }
        }
        let place = cursor.at;
        cursor.at += 1;
        let name = cursor.word();
        let kind = match name.as_str() {
            // What another program made: a drawing, mostly.
            "start_data" => {
                cursor.skip_data();
                continue;
            }
            "Globals" => Kind::Globals,
            "color" => Kind::Color,
            "style" => Kind::Style,
            "series" => Kind::Series,
            "S_G" | "start_glossary" => Kind::StartGlossary,
            "E_G" | "end_glossary" => Kind::EndGlossary,
            "start_flow" => Kind::StartFlow,
            "end_flow" => Kind::EndFlow,
            "start_hdrftr" => Kind::StartBand,
            "end_hdrftr" => Kind::EndBand,
            "start_footnote" => Kind::StartNote,
            "end_footnote" => Kind::EndNote,
            "T" | "text" => Kind::Text,
            "P" | "para" => Kind::Paragraph,
            "RS" | "row_start" => Kind::RowStart,
            "CE" | "cell_end" => Kind::CellEnd,
            "section" => Kind::Section,
            "page_break" => Kind::PageBreak,
            "column_break" => Kind::ColumnBreak,
            "S_F" | "start_field" => Kind::StartField,
            "FV" | "field_value" => Kind::FieldValue,
            "E_F" | "end_field" => Kind::EndField,
            "marker" => Kind::Marker,
            "picture" => Kind::Picture,
            "equation" => Kind::Equation,
            "object" | "graphics" => Kind::Object,
            "V" | "variable" => Kind::Variable,
            _ => Kind::Other,
        };
        let items = cursor.items(kind != Kind::Other, budget)?;
        budget.memory(size_of::<Statement>())?;
        all.push(Statement { kind, place, items });
    }
    if !is_ended {
        cursor.break_at();
    }
    Ok((all, cursor.broken))
}

struct Cursor<'a> {
    data: &'a [u8],
    at: usize,
    broken: Option<usize>,
}

impl Cursor<'_> {
    fn break_at(&mut self) {
        self.broken.get_or_insert(self.at);
    }

    /// The next byte, behind the end of a line that goes on.
    fn peek(&mut self) -> Option<u8> {
        loop {
            let rest = &self.data[self.at.min(self.data.len())..];
            let end = if rest.starts_with(b"\\\n") {
                2
            } else if rest.starts_with(b"\\\r\n") {
                3
            } else {
                return rest.first().copied();
            };
            self.at += end + usize::from(rest.get(end) == Some(&b' '));
        }
    }

    fn skip_line(&mut self) {
        let rest = &self.data[self.at..];
        self.at += rest.iter().position(|&byte| byte == b'\n').map_or(rest.len(), |at| at + 1);
    }

    /// Letters up to a sign that means something.
    fn word(&mut self) -> String {
        let mut word = String::new();
        while let Some(byte) = self.peek() {
            if byte.is_ascii_whitespace() || matches!(byte, b'<' | b'>' | b'"' | b':') {
                break;
            }
            word.push(char::from(byte));
            self.at += 1;
        }
        word
    }

    fn spaces(&mut self) -> Option<u8> {
        while let Some(byte) = self.peek() {
            if !byte.is_ascii_whitespace() {
                return Some(byte);
            }
            self.at += 1;
        }
        None
    }

    /// Items up to the end of the statement, and that end.
    fn items(&mut self, is_known: bool, budget: &mut Budget) -> Result<Vec<Item>, Error> {
        let mut items: Vec<Item> = Vec::new();
        loop {
            let Some(byte) = self.spaces() else {
                self.break_at();
                break;
            };
            let (word, is_text) = match byte {
                b'>' => {
                    self.at += 1;
                    break;
                }
                // What the program worked out last, or a list of values.
                b'<' => {
                    self.skip_nested();
                    continue;
                }
                b'"' => (self.text(), true),
                b':' => {
                    self.at += 1;
                    let value = match self.spaces() {
                        Some(b'"') => self.text(),
                        Some(b'<' | b'>') | None => String::new(),
                        Some(_) => self.word(),
                    };
                    budget.memory(size_of::<String>() + value.len())?;
                    if let Some(item) = items.last_mut() {
                        item.values.push(value);
                    }
                    continue;
                }
                _ => (self.word(), false),
            };
            if is_known {
                budget.memory(size_of::<Item>() + word.len())?;
                items.push(Item { word, is_text, values: Vec::new() });
            }
        }
        Ok(items)
    }

    /// Goes behind a statement in another one.
    fn skip_nested(&mut self) {
        let mut depth = 0;
        while let Some(byte) = self.peek() {
            match byte {
                b'"' => {
                    self.text();
                    continue;
                }
                b'<' => depth += 1,
                b'>' => depth -= 1,
                _ => {}
            }
            self.at += 1;
            if depth == 0 {
                return;
            }
        }
        self.break_at();
    }

    /// A text between quotes.
    fn text(&mut self) -> String {
        self.at += 1;
        let mut text = String::new();
        while let Some(byte) = self.peek() {
            self.at += 1;
            match byte {
                b'"' => return text,
                b'\\' => {
                    let Some(next) = self.peek() else { break };
                    self.at += 1;
                    text.push(if next == b'n' { '\n' } else { char::from(next) });
                }
                b'^' => {
                    if let Some(c) = self.folded() {
                        text.push(c);
                    }
                }
                // No text goes over the end of a line, but for `\n`.
                b'\n' | b'\r' => {}
                _ => text.push(char::from(byte)),
            }
        }
        self.break_at();
        text
    }

    /// A character that is written in letters: two of `a` to `p` for the four bits that each is, or three signs for 6, 5 and 5 bits. The
    /// first 256 are those of ISO 8859-1.
    fn folded(&mut self) -> Option<char> {
        let next = |cursor: &mut Self| {
            let byte = cursor.peek().filter(|&byte| byte != b'"');
            if byte.is_none() {
                cursor.break_at();
            }
            cursor.at += usize::from(byte.is_some());
            byte
        };
        let bits = |byte: u8| match byte {
            // The quote would be 2.
            b'`' => Some(2),
            b' '..=b'_' => Some(u32::from(byte - b' ')),
            _ => None,
        };
        let first = next(self)?;
        if first == b'^' {
            return Some('^');
        }
        let second = next(self)?;
        if let (b'a'..=b'p', b'a'..=b'p') = (first, second) {
            return Some(char::from((first - b'a') << 4 | (second - b'a')));
        }
        let third = next(self)?;
        let code = bits(first)? << 10 | bits(second)? << 5 | bits(third)?;
        Some(u16::try_from(code).ok().and_then(japanese).unwrap_or('\u{fffd}'))
    }

    /// Goes behind the lines of data, up to `<end_data>`. Data of Applixware can have data in them.
    fn skip_data(&mut self) {
        self.skip_line();
        let mut depth = 0u32;
        while self.at < self.data.len() {
            let line = &self.data[self.at..];
            if line.starts_with(b"<start_data") {
                depth += 1;
            } else if line.starts_with(b"<end_data") {
                if depth == 0 {
                    return self.skip_line();
                }
                depth -= 1;
            }
            self.skip_line();
        }
        self.break_at();
    }
}

/// A character of the set of Japan, JIS X 0208.
fn japanese(code: u16) -> Option<char> {
    let [high, low] = code.to_be_bytes();
    if !(0x21..=0x7e).contains(&high) || !(0x21..=0x7e).contains(&low) {
        return None;
    }
    // The same place in the set of Windows there.
    let first = high.div_ceil(2) + if high < 0x5f { 0x70 } else { 0xb0 };
    let second = if high % 2 == 0 { low + 0x7e } else { low + 0x1f + u8::from(low >= 0x60) };
    let bytes = [first, second];
    let text = charset::decode(932, &bytes);
    text.chars().next().filter(|&c| text.chars().count() == 1 && c != '\u{fffd}')
}

#[cfg(test)]
mod tests {
    use docmeleon_core::Limits;

    use super::*;

    fn all(text: &str) -> Vec<Statement> {
        let data = format!("*BEGIN WORDS VERSION=430 ENCODING=7BIT\n{text}\n*END WORDS\n");
        let (all, broken) = statements(data.as_bytes(), &mut Budget::new(&Limits::default())).unwrap();
        assert_eq!(broken, None);
        all
    }

    #[test]
    fn items() {
        let all = all(
            "<P \"Sta\\\n ndard\"lB:1:0:\"Bl^oeck\" bo\\\n ld shading : 18:\"\":\"\" >\n** a remark\n<T \"a\">",
        );
        assert_eq!(all.len(), 2);
        let item = |word: &str, is_text: bool, values: &[&str]| Item {
            word: word.into(),
            is_text,
            values: values.iter().map(|&value| value.into()).collect(),
        };
        assert_eq!(
            all[0].items,
            [
                item("Standard", true, &[]),
                item("lB", false, &["1", "0", "Bläck"]),
                item("bold", false, &[]),
                item("shading", false, &["18", "", ""]),
            ]
        );
        assert_eq!((all[0].text(), all[1].text()), (Some("Standard"), Some("a")));
    }

    #[test]
    fn letters() {
        let all = all(r#"<text "a ^^ \"b\" \\ c\nd^aj^oe ^))0^13<^()&">"#);
        assert_eq!(all[0].text(), Some("a ^ \"b\" \\ c\nd\tä グ日・"));
    }

    #[test]
    fn what_was_worked_out_is_left_out() {
        let all = all(
            "<S_F outDated\n<start_eval_value>\n<S_F>\n<T \"a > b\">\n<E_F>\n<end_eval_value>\n>\n<T \"date\">",
        );
        assert_eq!(all.iter().map(|one| one.kind).collect::<Vec<_>>(), [Kind::StartField, Kind::Text]);
        assert!(all[0].item("outDated").is_some());
    }

    #[test]
    fn data() {
        let text = "<object \"a\" docType:66 appType:2>\n<start_data binary >\n<T 49\n<end_data>\n<object \"b\">\n<start_data Applix>\n\
                    *BEGIN GRAPHICS\n<start_data ascii >\n<end_data>\n*END GRAPHICS\n<end_data>\n<T \"c\">";
        let all = all(text);
        assert_eq!(
            all.iter().map(|one| one.kind).collect::<Vec<_>>(),
            [Kind::Object, Kind::Object, Kind::Text]
        );
    }
}
