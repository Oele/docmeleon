//! The codes in a text. Each has its number before and behind its value, and some have no value.

use crate::file::word;

/// What stands in a text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Code<'a> {
    /// Letters, in the character set of their font.
    Letters(&'a [u8]),
    /// The font with this number, or that of the style again.
    Font(Option<u8>),
    /// The size in tenths of a point.
    Size(Option<u16>),
    Italic(Option<bool>),
    Weight(Option<u16>),
    /// Up or down, or back to the line.
    Raised(Option<bool>),
    Underline(Option<u8>),
    /// Room between letters, in thousandths of their size.
    Tracking(Option<i16>),
    /// Room between two letters.
    Kerning(i16),
    Strike(Option<bool>),
    Color(Option<[u8; 3]>),
    /// Along which edges the paragraph is.
    Alignment(Option<u8>),
    /// The name of a field to merge begins, or ends.
    Merge(bool),
    /// A number that the program counts: its style, its value and its bits.
    Number(u16, u8, u8),
    /// The style of the paragraph.
    Style(u16),
    HardHyphen,
    SoftHyphen,
    Tab,
    End,
    NewColumn,
    NewPage,
    /// One that no file has shown yet.
    Unknown,
}

/// The size of a code that takes away the tracking of the style, and says nothing else.
pub(crate) const NO_TRACKING: i16 = 0x4ff;
/// The number of the code for the style of a paragraph.
const STYLE: u8 = 0x1c;
/// The longest code with a value that is still looked for if its number is not known.
const LONGEST: usize = 24;

/// How long the codes with a value are.
fn len(code: u8) -> Option<usize> {
    Some(match code {
        0x01 | 0x03 | 0x05 | 0x06 | 0x0d | 0x17 => 3,
        0x02 | 0x04 | 0x07 | 0x08 | 0x1c => 4,
        0x19 => 5,
        0x15 | 0x1a => 6,
        _ => return None,
    })
}

/// The codes of a text, each with its place.
pub(crate) struct Codes<'a> {
    text: &'a [u8],
    at: usize,
}

impl<'a> Codes<'a> {
    pub(crate) fn new(text: &'a [u8]) -> Codes<'a> {
        Codes { text, at: 0 }
    }
}

impl<'a> Iterator for Codes<'a> {
    type Item = (usize, Code<'a>);

    fn next(&mut self) -> Option<Self::Item> {
        let (from, rest) = (self.at, self.text.get(self.at..)?);
        let &first = rest.first()?;
        let letters = rest.iter().take_while(|&&byte| byte >= 0x20).count();
        if letters > 0 {
            self.at += letters;
            return Some((from, Code::Letters(&rest[..letters])));
        }
        let whole = len(first).and_then(|len| rest.get(..len)).filter(|code| code.last() == Some(&first));
        let (len, code) = match whole {
            // In a cell that was made empty the first byte can be gone.
            None if first == 0 && rest.get(3) == Some(&STYLE) => (4, Code::Style(word(rest, 1))),
            Some(code) => (code.len(), with_value(first, &code[1..code.len() - 1])),
            None => alone(first, rest),
        };
        self.at += len;
        Some((from, code))
    }
}

fn with_value<'a>(code: u8, value: &[u8]) -> Code<'a> {
    let (small, large) = (value[0], word(value, 0));
    match code {
        0x01 => Code::Font((small != 0xff).then_some(small)),
        0x02 => Code::Size((large != 0).then_some(large)),
        0x03 => Code::Italic((small != 0).then_some(small == 2)),
        0x04 => Code::Weight((large != 0xffff).then_some(large)),
        0x05 => Code::Raised((small & 0x80 == 0).then_some(small & 1 == 0)),
        0x06 => Code::Underline((small != 0).then_some(small)),
        0x07 => Code::Tracking(Some(large as i16).filter(|&value| value != NO_TRACKING)),
        0x08 => Code::Kerning(large as i16),
        0x0d => Code::Strike((small != 0).then_some(small == 2)),
        0x15 => Code::Color((value[3] == 0).then_some([value[0], value[1], value[2]])),
        0x17 => Code::Alignment((small < 4).then_some(small)),
        0x19 => Code::Merge(value[2] == 0),
        0x1a => Code::Number(large, value[2], value[3]),
        _ => Code::Style(large),
    }
}

/// A code without a value, or one that is not known.
fn alone<'a>(code: u8, rest: &[u8]) -> (usize, Code<'a>) {
    let known = match code {
        0x09 => Code::HardHyphen,
        0x0a | 0x0b => Code::SoftHyphen,
        0x0e => Code::Tab,
        0x10 => Code::End,
        0x11 => Code::NewColumn,
        0x12 => Code::NewPage,
        _ => {
            // Its value goes with it, if what is between it and the next one of the same number can be no text.
            let next = rest.iter().take(LONGEST).skip(1).position(|&byte| byte == code);
            let is_value = |len: &usize| rest[1..=*len].iter().any(|&byte| byte < 0x20);
            return (next.filter(is_value).map_or(1, |len| len + 2), Code::Unknown);
        }
    };
    (1, known)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codes_and_letters() {
        let text = b"a\x03\x02\x03b\x1c\x46\x00\x1c\x02\x00\x00\x02c\x0b\x10";
        let codes: Vec<_> = Codes::new(text).map(|(_, code)| code).collect();
        assert_eq!(
            codes,
            [
                Code::Letters(b"a"),
                Code::Italic(Some(true)),
                Code::Letters(b"b"),
                Code::Style(70),
                Code::Size(None),
                Code::Letters(b"c"),
                Code::SoftHyphen,
                Code::End,
            ]
        );
    }

    #[test]
    fn what_is_not_known_takes_no_text_with_it() {
        let read = |text| Codes::new(text).collect::<Vec<_>>();
        assert_eq!(read(b"\x14\x01\x00\x14a"), [(0, Code::Unknown), (4, Code::Letters(b"a"))]);
        assert_eq!(read(b"\x14ab\x14"), [(0, Code::Unknown), (1, Code::Letters(b"ab")), (3, Code::Unknown)]);
        // One that is cut off.
        assert_eq!(read(b"\x1c\x46"), [(0, Code::Unknown), (1, Code::Letters(b"F"))]);
    }
}
