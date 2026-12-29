//! What is in a text: letters, and marks between `<` and `>`.
//!
//! A paragraph ends with an empty line, and one without anything in it is an empty line by itself. The end of any other line is
//! only one of the file. A `>` at the start of a line ends the text; elsewhere it is a letter.

/// How long a mark can be. The longest that programs write are those with the commands of fields.
const LONGEST_MARK: usize = 1 << 16;

/// Marks that have a text in them: a note, headers and footers, and a remark.
const WITH_TEXT: &[u8] = b"FHhN";

/// A piece of a text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Code<'a> {
    /// Letters as they stand in the file.
    Text(&'a [u8]),
    /// One letter that the file writes in another way.
    Letter(u8),
    /// A code below 0x20.
    Sign(u8),
    /// A look that begins or ends.
    Look {
        /// Its number.
        number: u8,
        /// Whether it begins.
        is_on: bool,
    },
    /// What stands between `<:` and `>`.
    Mark(&'a [u8]),
    /// The same of a mark with a text in it, up to the end of the line. Its paragraphs come next.
    Story(&'a [u8]),
    /// Something that is no mark, though it begins as one.
    Damage,
    /// The end of the paragraph.
    End,
}

/// A place in a text, from where it is read on.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Cursor<'a> {
    data: &'a [u8],
    at: usize,
    /// Nothing has come since the line began.
    is_new_line: bool,
    /// The set of characters. Letters of some have two bytes, the second of which can look like a sign.
    set: u16,
    /// How many bytes were gone through since [`Cursor::steps`] was asked last.
    steps: usize,
}

/// Whether a set of characters has letters of two bytes.
pub(crate) fn has_pairs(set: u16) -> bool {
    matches!(set, 932 | 936 | 949 | 950)
}

fn is_line_end(byte: u8) -> bool {
    matches!(byte, b'\r' | b'\n')
}

impl<'a> Cursor<'a> {
    pub(crate) fn new(data: &'a [u8], at: usize, set: u16) -> Cursor<'a> {
        Cursor { data, at, is_new_line: true, set, steps: 0 }
    }

    /// Where it is.
    pub(crate) fn at(&self) -> usize {
        self.at
    }

    /// What comes from here to the end of the file.
    pub(crate) fn rest(&self) -> &'a [u8] {
        self.data.get(self.at..).unwrap_or_default()
    }

    /// Whether the text that was gone past had an end: a sign, or with the file after a whole line.
    pub(crate) fn is_whole(&self) -> bool {
        const END_OF_FILE: u8 = 0x1a;
        let before = &self.data[..self.at.min(self.data.len())];
        let before = before.strip_suffix(&[END_OF_FILE]).unwrap_or(before);
        before.last().is_none_or(|&byte| byte == b'>' || is_line_end(byte))
    }

    /// How many bytes were gone through since this was asked last.
    pub(crate) fn steps(&mut self) -> usize {
        std::mem::take(&mut self.steps)
    }

    fn byte(&self, ahead: usize) -> Option<u8> {
        self.data.get(self.at + ahead).copied()
    }

    /// Takes so many bytes.
    fn take(&mut self, count: usize) -> &'a [u8] {
        let taken = self.data.get(self.at..self.at + count).unwrap_or_default();
        self.at += taken.len();
        self.steps += taken.len();
        taken
    }

    /// Takes the end of a line, if one is here.
    fn line_end(&mut self) -> bool {
        let long = match (self.byte(0), self.byte(1)) {
            (Some(b'\r'), Some(b'\n')) => 2,
            (Some(b'\r' | b'\n'), _) => 1,
            _ => return false,
        };
        self.take(long);
        true
    }

    /// How many bytes the letter here has.
    fn letter(&self, at: usize) -> usize {
        // Japanese has letters of one byte among the others.
        let is_first =
            |byte: u8| matches!(byte, 0x81..=0x9f | 0xe0..=0xfe) || self.set != 932 && byte >= 0xa0;
        let is_pair = has_pairs(self.set)
            && self.data.get(at).copied().is_some_and(is_first)
            && self.data.get(at + 1).is_some_and(|&second| second >= 0x40);
        1 + usize::from(is_pair)
    }

    /// Begins a paragraph, and gives the name of its style, if it says one. None at the end of the text, which it goes past.
    pub(crate) fn paragraph(&mut self) -> Option<Option<&'a [u8]>> {
        match self.byte(0) {
            None => return None,
            Some(b'>') => {
                self.take(1);
                // What follows stands in the line in which the mark with this text began.
                self.is_new_line = false;
                return None;
            }
            Some(_) => self.is_new_line = true,
        }
        Some(self.style())
    }

    /// The name between two `@`. Two that stand together are one of the text.
    fn style(&mut self) -> Option<&'a [u8]> {
        if self.byte(0) != Some(b'@') || self.byte(1) == Some(b'@') {
            return None;
        }
        let from = self.at + 1;
        let mut at = from;
        loop {
            match self.data.get(at)? {
                b'@' => break,
                byte if is_line_end(*byte) => return None,
                b'<' => at += short(self.data.get(at..)?).map_or(1, |(_, long)| long),
                _ => at += self.letter(at),
            }
        }
        self.take(at + 1 - self.at);
        Some(&self.data[from..at])
    }

    /// The next piece of the paragraph.
    pub(crate) fn next(&mut self) -> Code<'a> {
        loop {
            let Some(byte) = self.byte(0) else { return Code::End };
            if is_line_end(byte) {
                self.line_end();
                if self.is_new_line {
                    return Code::End;
                }
                self.is_new_line = true;
                continue;
            }
            if byte == b'>' {
                if self.is_new_line {
                    return Code::End;
                }
                // The program writes two of them for one, and reads one as well.
                self.take(1 + usize::from(self.byte(1) == Some(b'>')));
                return Code::Letter(b'>');
            }
            self.is_new_line = false;
            return match byte {
                b'<' => self.mark(),
                0..0x20 if byte != b'\t' => {
                    self.take(1);
                    Code::Sign(byte)
                }
                _ => self.text(),
            };
        }
    }

    fn text(&mut self) -> Code<'a> {
        let is_text = |&byte: &u8| (byte >= 0x20 || byte == b'\t') && !matches!(byte, b'<' | b'>');
        let mut at = self.at;
        while self.data.get(at).is_some_and(is_text) {
            at += self.letter(at);
        }
        Code::Text(self.take(at.min(self.data.len()) - self.at))
    }

    fn mark(&mut self) -> Code<'a> {
        let rest = &self.data[self.at..];
        if let Some((code, long)) = short(rest) {
            self.take(long);
            return code;
        }
        let Some(kind) = rest.strip_prefix(b"<:").and_then(|rest| rest.first()) else {
            // Some files have the letter by itself.
            self.take(1);
            return if rest.starts_with(b"<:") { Code::Damage } else { Code::Letter(b'<') };
        };
        let rest = &rest[2..rest.len().min(LONGEST_MARK)];
        let mut at = 0;
        let mut depth = 0;
        while let Some(&byte) = rest.get(at) {
            match byte {
                b'<' if rest.get(at + 1) == Some(&b':') => {
                    depth += 1;
                    at += 2;
                }
                b'<' => at += short(&rest[at..]).map_or(1, |(_, long)| long),
                b'>' if depth == 0 => {
                    self.take(at + 3);
                    return Code::Mark(&rest[..at]);
                }
                b'>' => {
                    depth -= 1;
                    at += 1;
                }
                // The first byte after an H is a number, which can be anything.
                _ if is_line_end(byte) && at > 0 && WITH_TEXT.contains(kind) => {
                    self.take(at + 2);
                    self.line_end();
                    return Code::Story(&rest[..at]);
                }
                _ => at += self.letter(self.at + 2 + at),
            }
        }
        self.steps += at;
        self.take(2);
        Code::Damage
    }

    /// Goes past what is left of a text, and the texts in it.
    pub(crate) fn skip(&mut self) {
        let mut depth = 1u32;
        while depth > 0 {
            if self.paragraph().is_none() {
                if self.at >= self.data.len() {
                    return;
                }
                depth -= 1;
                if depth == 0 {
                    return;
                }
            }
            loop {
                match self.next() {
                    Code::End => break,
                    Code::Story(_) => {
                        depth += 1;
                        break;
                    }
                    _ => {}
                }
            }
        }
    }
}

/// The short marks: letters, signs and looks. Also how long it is.
fn short<'a>(rest: &[u8]) -> Option<(Code<'a>, usize)> {
    let of = *rest.strip_prefix(b"<")?.first()?;
    let long = match of {
        b'<' => return Some((Code::Letter(b'<'), 2)),
        b';' | b'[' => 3,
        b'*' | b'/' | b'\\' | b'+' | b'-' => 4,
        _ => return None,
    };
    if rest.get(long - 1) != Some(&b'>') {
        return None;
    }
    let value = rest[2];
    let code = match of {
        b';' => Code::Letter(b'>'),
        b'[' => Code::Letter(b'['),
        b'*' => Code::Sign(value.wrapping_sub(0x20)),
        b'/' => Code::Letter(value.wrapping_add(0x40)),
        b'\\' => Code::Letter(value.wrapping_add(0x80)),
        _ => Code::Look { number: value.wrapping_sub(0x20), is_on: of == b'+' },
    };
    Some((code, long))
}

/// The bytes of a name or of a mark's text, without what the file writes in another way.
pub(crate) fn plain(bytes: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(bytes.len());
    let mut at = 0;
    while at < bytes.len() {
        match short(&bytes[at..]) {
            Some((Code::Letter(byte) | Code::Sign(byte), long)) => {
                out.push(byte);
                at += long;
            }
            Some((_, long)) => at += long,
            None => {
                out.push(bytes[at]);
                at += 1;
            }
        }
    }
    out
}

/// Parts a mark's arguments at the commas. A comma in a short mark is part of that.
pub(crate) fn arguments(mark: &[u8]) -> impl Iterator<Item = &[u8]> {
    let mut rest = Some(mark);
    std::iter::from_fn(move || {
        let bytes = rest?;
        let mut at = 0;
        while at < bytes.len() && bytes[at] != b',' {
            at += short(&bytes[at..]).map_or(1, |(_, long)| long);
        }
        let at = at.min(bytes.len());
        rest = bytes.get(at + 1..);
        Some(&bytes[..at])
    })
}

/// The number that these bytes begin with, behind spaces; 0 if there is none.
pub(crate) fn number(bytes: &[u8]) -> i64 {
    let bytes = bytes.trim_ascii_start();
    let (is_negative, digits) = match bytes.split_first() {
        Some((b'-', digits)) => (true, digits),
        _ => (false, bytes),
    };
    let digits = digits.iter().take_while(|byte| byte.is_ascii_digit()).take(12);
    let number = digits.fold(0, |number, digit| number * 10 + i64::from(digit - b'0'));
    if is_negative { -number } else { number }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn all(text: &[u8]) -> Vec<(Option<&[u8]>, Vec<Code<'_>>)> {
        let mut cursor = Cursor::new(text, 0, 1252);
        let mut out = Vec::new();
        while let Some(style) = cursor.paragraph() {
            let mut codes = Vec::new();
            loop {
                match cursor.next() {
                    Code::End => break,
                    code => codes.push(code),
                }
            }
            out.push((style, codes));
        }
        out
    }

    #[test]
    fn lines_and_paragraphs() {
        let found = all(b"@Title@One \r\ntwo\r\n\r\n\r\n@Bullet@\r\n\tC:\\>> a>\r\n\r\n>\r\nnot this");
        let text = |bytes: &'static [u8]| Code::Text(bytes);
        assert_eq!(
            found,
            [
                (Some(&b"Title"[..]), vec![text(b"One "), text(b"two")]),
                (None, vec![]),
                (Some(b"Bullet"), vec![]),
                (None, vec![text(b"\tC:\\"), Code::Letter(b'>'), text(b" a"), Code::Letter(b'>')]),
            ]
        );
    }

    #[test]
    fn marks_of_each_kind() {
        let found = all(b"@@home<<a<;><[>b</R><\\i><**><+!>c<-!><:p<* >><:f240,,><?><:x\n\n");
        let codes = &found[0].1;
        let (text, letter, sign) = (|b: &'static [u8]| Code::Text(b), Code::Letter, Code::Sign);
        let look = |is_on| Code::Look { number: 1, is_on };
        let first = [text(b"@@home"), letter(b'<'), text(b"a"), letter(b'>'), letter(b'['), text(b"b")];
        assert_eq!(codes[..6], first);
        assert_eq!(codes[6..11], [letter(0x92), letter(0xe9), sign(10), look(true), text(b"c")]);
        assert_eq!(codes[11..14], [look(false), Code::Mark(b"p<* >"), Code::Mark(b"f240,,")]);
        assert_eq!(codes[14..17], [letter(b'<'), text(b"?"), letter(b'>')]);
        assert_eq!(codes[17..], [Code::Damage, text(b"x")]);
        assert_eq!(found[0].0, None);
    }

    #[test]
    fn a_text_within_a_text() {
        let mut cursor = Cursor::new(b"a<:F\r\n@Note@n<:h<*.>\n>\n\r\n>\r\nb\r\n\r\n>c", 0, 1252);
        assert_eq!(cursor.paragraph(), Some(None));
        assert_eq!([cursor.next(), cursor.next()], [Code::Text(b"a"), Code::Story(b"F")]);
        assert_eq!(cursor.paragraph(), Some(Some(&b"Note"[..])));
        assert_eq!([cursor.next(), cursor.next()], [Code::Text(b"n"), Code::Story(b"h<*.>")]);
        assert_eq!(cursor.paragraph(), None);
        assert_eq!(cursor.next(), Code::End);
        assert_eq!(cursor.paragraph(), None);
        assert_eq!([cursor.next(), cursor.next()], [Code::Text(b"b"), Code::End]);
        assert_eq!((cursor.paragraph(), cursor.at()), (None, 34));

        let mut cursor = Cursor::new(b"a<:F\n@Note@n<:h<*.>\n>\n\n>\nb\n\n>c", 0, 1252);
        cursor.skip();
        assert_eq!(cursor.byte(0), Some(b'c'));
    }

    #[test]
    fn letters_of_two_bytes_hide_signs() {
        let mut cursor = Cursor::new(b"@\xa4@\xbcA@\xad\xb6@\n", 0, 950);
        assert_eq!(cursor.paragraph(), Some(Some(&b"\xa4@\xbcA"[..])));
        assert_eq!(cursor.next(), Code::Text(b"\xad\xb6@"));
        let mut cursor = Cursor::new(b"@\x83@\xb1@\xb2\n", 0, 932);
        assert_eq!(cursor.paragraph(), Some(Some(&b"\x83@\xb1"[..])));
    }

    #[test]
    fn arguments_and_numbers() {
        let found: Vec<_> = arguments(b"240,2A<*,>b,-7,").collect();
        assert_eq!(found, [&b"240"[..], b"2A<*,>b", b"-7", b""]);
        assert_eq!([number(b" -17x"), number(b"x"), number(b"12")], [-17, 0, 12]);
        assert_eq!(plain(b"a<<b<\\i><+!><"), b"a<b\xe9<");
    }
}
