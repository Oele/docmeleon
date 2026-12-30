//! The letters and the codes of a paragraph.

use std::ops::Range;

/// What a code begins with.
const SET: u16 = 1;
const OBJECT: u16 = 2;
const FIELD: u16 = 3;
/// What a field has before its length at the end.
const FIELD_END: u16 = 0xff;

/// The text of a paragraph: its letters with the codes between them, one number for each letter. In files of the first four versions
/// a letter is a byte, and later it is one of UTF-16.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Text {
    pub(crate) units: Vec<u16>,
    pub(crate) is_wide: bool,
    /// Some bytes were no letters.
    pub(crate) is_damaged: bool,
}

/// What comes next in a text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Sign<'t> {
    Letter(u16),
    /// From here on this is so.
    Set {
        what: u16,
        value: u16,
    },
    /// The next object of the paragraph stands here.
    Object,
    /// What is in a field: what it is, and what belongs to that.
    Field(&'t [u16]),
    /// The beginning of a code without the rest.
    Broken,
}

impl Text {
    /// From a paragraph with a byte a letter.
    pub(crate) fn narrow(bytes: &[u8]) -> Text {
        Text { units: bytes.iter().map(|&byte| byte.into()).collect(), is_wide: false, is_damaged: false }
    }

    /// From one with so many letters of UTF-16. If there is less room than they need, they are UTF-8: all of them, or if `has_plain_codes`
    /// only the stretches between the codes.
    pub(crate) fn wide(bytes: &[u8], count: usize, has_plain_codes: bool) -> Text {
        let mut text = Text { units: Vec::new(), is_wide: true, is_damaged: false };
        let words: Vec<u16> = crate::bytes::words(bytes).collect();
        if words.len() == count {
            text.units = words;
            return text;
        }
        if !has_plain_codes {
            text.utf8(bytes);
        } else {
            let mut at = 0;
            while at < words.len() {
                if let Some(len) = len_of_code(&words[at..], true) {
                    text.units.extend(&words[at..at + len]);
                    at += len;
                } else {
                    let is_code = |unit: &u16| matches!(*unit, SET | OBJECT | FIELD);
                    // The first is part of the stretch in any case.
                    let len = 1 + words[at + 1..].iter().take_while(|unit| !is_code(unit)).count();
                    text.utf8(&bytes[2 * at..2 * (at + len)]);
                    at += len;
                }
            }
        }
        text.is_damaged |= text.units.len() != count;
        text
    }

    /// Adds letters of UTF-8, in which each half of a pair may stand by itself, with a byte FF at the end if they were odd.
    fn utf8(&mut self, bytes: &[u8]) {
        let bytes = bytes.strip_suffix(&[0xff]).unwrap_or(bytes);
        let mut at = 0;
        while let Some(&first) = bytes.get(at) {
            let (more, start) = match first {
                0..0x80 => (0, u32::from(first)),
                0xc0..0xe0 => (1, u32::from(first & 0x1f)),
                0xe0..0xf0 => (2, u32::from(first & 0x0f)),
                0xf0..0xf8 => (3, u32::from(first & 0x07)),
                _ => (usize::MAX, 0),
            };
            let rest = bytes.get(at + 1..).unwrap_or_default();
            let rest = rest.get(..more).filter(|rest| rest.iter().all(|byte| byte & 0xc0 == 0x80));
            let Some(rest) = rest else {
                self.units.push(0xfffd);
                self.is_damaged = true;
                at += 1;
                continue;
            };
            let code = rest.iter().fold(start, |code, byte| code << 6 | u32::from(byte & 0x3f));
            match u16::try_from(code) {
                Ok(unit) => self.units.push(unit),
                Err(_) => {
                    let c = char::from_u32(code).unwrap_or(char::REPLACEMENT_CHARACTER);
                    self.units.extend_from_slice(c.encode_utf16(&mut [0; 2]));
                }
            }
            at += 1 + more;
        }
    }

    /// Its letters and codes, each with where it is.
    pub(crate) fn signs(&self) -> impl Iterator<Item = (Range<usize>, Sign<'_>)> {
        let mut at = 0;
        std::iter::from_fn(move || {
            let rest = &self.units[at..];
            let first = *rest.first()?;
            let len = len_of_code(rest, self.is_wide);
            let sign = match (first, len) {
                (SET | OBJECT | FIELD, None) => Sign::Broken,
                (OBJECT, Some(_)) => Sign::Object,
                (FIELD, Some(len)) => {
                    let head = if self.is_wide { 2 } else { 3 };
                    Sign::Field(&rest[head..len - if self.is_wide { 3 } else { 4 }])
                }
                (SET, Some(_)) if self.is_wide => Sign::Set { what: rest[1], value: rest[2] },
                (SET, Some(_)) => Sign::Set { what: rest[1], value: rest[2] | rest[3] << 8 },
                _ => Sign::Letter(first),
            };
            let from = at;
            at += len.unwrap_or(1);
            Some((from..at, sign))
        })
    }

    /// How many objects its codes ask for.
    pub(crate) fn objects(&self) -> usize {
        self.signs().filter(|(_, sign)| *sign == Sign::Object).count()
    }
}

/// How long the code is that begins here; none if there is none, or only its beginning.
fn len_of_code(rest: &[u16], is_wide: bool) -> Option<usize> {
    let first = *rest.first()?;
    let len = match first {
        SET => 4 + if is_wide { 0 } else { 3 },
        OBJECT => 5 + if is_wide { 0 } else { 5 },
        // Its length without one is after its first number, and again before its last one.
        FIELD if is_wide => {
            let len = usize::from(*rest.get(1)?);
            let is_whole = rest.get(len + 3) == Some(&FIELD_END) && rest.get(len + 4) == rest.get(1);
            is_whole.then_some(len + 6)?
        }
        FIELD => {
            let len = usize::from(*rest.get(1)?) | usize::from(*rest.get(2)?) << 8;
            let is_whole =
                rest.get(len + 4) == Some(&FIELD_END) && rest.get(len + 5..len + 7) == rest.get(1..3);
            is_whole.then_some(len + 8)?
        }
        _ => return None,
    };
    (rest.get(len - 1) == Some(&first)).then_some(len)
}

/// The three kinds of letters for which a wide file has fonts and sizes of their own.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub(crate) enum Script {
    #[default]
    Latin,
    /// Chinese, Japanese and Korean.
    Asian,
    /// Those that go from right to left or change with what is beside them.
    Complex,
}

impl Script {
    /// That of a letter; none for signs that go with the letters before them.
    pub(crate) fn of(c: char) -> Option<Script> {
        match u32::from(c) {
            0..0x41 | 0x5b..0x61 | 0x7b..0xc0 | 0x2000..0x2e80 | 0xe000..0xf900 => None,
            0x0590..0x1100 | 0x1700..0x1800 | 0xfb1d..0xfe00 | 0xfe70..0xff00 => Some(Script::Complex),
            0x1100..0x1200 | 0x2e80..0xd800 | 0xf900..0xfb00 | 0xfe30..0xfe50 | 0xff00..0xffef => {
                Some(Script::Asian)
            }
            0x20000..0x40000 => Some(Script::Asian),
            _ => Some(Script::Latin),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codes_are_not_letters() {
        let bytes = b"a\x01\x08\x07\0\x05\0\x01b\x02\0\0\0\0\0\0\0\0\x02\x03\x02\0\x01xy\xff\x02\0\x03c\x01";
        let text = Text::narrow(bytes);
        let signs: Vec<_> = text.signs().map(|(_, sign)| sign).collect();
        let expected = [
            Sign::Letter(97),
            Sign::Set { what: 8, value: 7 },
            Sign::Letter(98),
            Sign::Object,
            Sign::Field(&[1, 120, 121]),
            Sign::Letter(99),
            Sign::Broken,
        ];
        assert_eq!(signs, expected);
        assert_eq!(text.objects(), 1);
    }

    #[test]
    fn letters_that_were_packed() {
        let units: Vec<u16> = "é\u{1d11e}abcd".encode_utf16().collect();
        // Each half of the pair by itself, and a byte to make it even.
        let packed = b"\xc3\xa9\xed\xa0\xb4\xed\xb4\x9eabcd";
        assert_eq!(Text::wide(packed, 7, false).units, units);
        let odd = [&packed[..], b"\xc2\xa0c\xff"].concat();
        let text = Text::wide(&odd, 9, false);
        assert_eq!((text.units.len(), text.is_damaged), (9, false));
        // Between codes that are as they were.
        let code = [1, 0, 8, 0, 7, 0, 1, 0];
        let bytes = [b"abc\xff".as_slice(), &code, b"defg"].concat();
        let text = Text::wide(&bytes, 11, true);
        let letters = |text: &Text| text.signs().filter(|(_, sign)| matches!(sign, Sign::Letter(_))).count();
        assert_eq!((text.is_damaged, letters(&text)), (false, 7));
        assert!(Text::wide(b"\xff\xfe\x80a", 4, false).is_damaged);
    }

    #[test]
    fn letters_by_script() {
        let scripts = ['a', 'é', 'я', 'א', 'ไ', '漢', 'カ', ' ', '1', '•'].map(Script::of);
        let (latin, asian, complex) = (Some(Script::Latin), Some(Script::Asian), Some(Script::Complex));
        assert_eq!(scripts, [latin, latin, latin, complex, complex, asian, asian, None, None, None]);
    }
}
