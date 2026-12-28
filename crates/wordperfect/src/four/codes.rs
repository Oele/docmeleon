//! The codes of a text.
//!
//! A text is a row of bytes. Those of ASCII stand for themselves. Codes are one byte, or more, and then the last one is the same as the
//! first. How long they are goes by the first byte, or they go on up to that last byte.

/// The first byte of the longer codes.
const LONG: u8 = 0xc0;

/// How long the longer codes are, from end to end; 0 if they say it themselves.
const LENGTHS: [u8; 56] = [
    6, 4, 3, 5, 5, 6, 4, 6, 8, 42, 3, 6, 4, 3, 4, 3, // 0xc0
    6, 0, 0, 4, 4, 4, 6, 0, 4, 4, 4, 4, 0, 24, 4, 0, // 0xd0
    4, 3, 0, 150, 6, 23, 11, 3, 3, 0, 0, 32, 4, 0, 44, 18, // 0xe0
    6, 106, 0, 100, 4, 0, 5, 0, // 0xf0
];

/// Something in a text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Code<'a> {
    /// Letters of ASCII.
    Letters(&'a [u8]),
    /// A code of one byte: below 0x20, or 0x7f to 0xbf.
    Single(u8),
    /// A longer code, 0xc0 to 0xf7, and what is between its first and its last byte.
    Long(u8, &'a [u8]),
    /// A zero, a byte that means nothing, or one that starts a code that does not end.
    Stray(u8),
}

impl Code<'_> {
    /// How many bytes it is in a file.
    pub fn len(&self) -> usize {
        match self {
            Code::Letters(letters) => letters.len(),
            Code::Single(_) | Code::Stray(_) => 1,
            Code::Long(_, data) => data.len() + 2,
        }
    }

    /// Whether it is nothing: letters without any.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

/// The codes of a text, each with its place.
pub fn codes(text: &[u8]) -> Codes<'_> {
    Codes { text, at: 0, failed: 0 }
}

/// Goes through the codes of a text.
#[derive(Clone, Debug)]
pub struct Codes<'a> {
    text: &'a [u8],
    at: usize,
    /// How many codes with a text in them did not end where the codes of that text say.
    failed: u8,
}

/// No more often than this it is tried to find the end of a code by the codes in it: that may take all of the file each time.
const MOST_FAILED: u8 = 16;

/// The end of a longer code if it goes by the bytes only.
fn simple_end(text: &[u8], at: usize) -> Option<usize> {
    let code = text[at];
    match usize::from(*LENGTHS.get(usize::from(code.checked_sub(LONG)?))?) {
        0 => {
            let len = text[at + 1..].iter().position(|&byte| byte == code)?;
            Some(at + len + 2)
        }
        len => (text.get(at + len - 1) == Some(&code)).then_some(at + len),
    }
}

/// Where the text in a code starts, for those that have one.
fn text_in(text: &[u8], at: usize) -> Option<usize> {
    let from = match text[at] {
        0xd1 | 0xe9 => 7,
        0xd2 => 6,
        0xea => 1,
        0xed => 2,
        0xf2 => 5,
        0xe2 => {
            let head = text.get(at + 7..)?;
            // How many lines it has on each page comes before.
            7 + head.iter().take(256).position(|&byte| byte == 0xff)? + 3
        }
        _ => return None,
    };
    Some(at + from)
}

/// The end of a code with a text in it. That has codes too, in which the last byte may be as well.
fn end(text: &[u8], at: usize) -> Option<usize> {
    let code = text[at];
    let mut next = text_in(text, at)?;
    loop {
        let byte = *text.get(next)?;
        if code == 0xd1 {
            // After the text come two bytes more.
            if byte == 0xff && text.get(next + 3) == Some(&code) {
                return Some(next + 4);
            }
        } else if byte == code {
            return Some(next + 1);
        }
        next = if byte < LONG { next + 1 } else { simple_end(text, next).unwrap_or(next + 1) };
    }
}

impl<'a> Iterator for Codes<'a> {
    type Item = (usize, Code<'a>);

    fn next(&mut self) -> Option<(usize, Code<'a>)> {
        let (at, text) = (self.at, self.text);
        let rest = &text[at..];
        let code = match *rest.first()? {
            b' '..=b'~' => {
                let len = rest.iter().position(|byte| !(b' '..=b'~').contains(byte)).unwrap_or(rest.len());
                Code::Letters(&rest[..len])
            }
            0 => Code::Stray(0),
            byte @ ..LONG => Code::Single(byte),
            byte => {
                let mut found = None;
                if self.failed < MOST_FAILED && text_in(text, at).is_some() {
                    found = end(text, at);
                    self.failed += u8::from(found.is_none());
                }
                match found.or_else(|| simple_end(text, at)) {
                    Some(end) => Code::Long(byte, &text[at + 1..end - 1]),
                    None => Code::Stray(byte),
                }
            }
        };
        self.at += code.len();
        Some((at, code))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn all(text: &[u8]) -> Vec<Code<'_>> {
        codes(text).map(|(_, code)| code).collect()
    }

    #[test]
    fn codes_of_a_text() {
        let text = b"\xc1\x02\x04\xc1It\x9dis\x9c\r\xe1\xe1\xe1so.\n\0\xc1\x01";
        let expected = [
            Code::Long(0xc1, b"\x02\x04"),
            Code::Letters(b"It"),
            Code::Single(0x9d),
            Code::Letters(b"is"),
            Code::Single(0x9c),
            Code::Single(b'\r'),
            Code::Long(0xe1, b"\xe1"),
            Code::Letters(b"so."),
            Code::Single(b'\n'),
            Code::Stray(0),
            Code::Stray(0xc1),
            Code::Single(1),
        ];
        assert_eq!(all(text), expected);
        assert_eq!(codes(text).map(|(at, _)| at).collect::<Vec<_>>()[..4], [0, 4, 6, 7]);
    }

    #[test]
    fn codes_with_a_text_in_them() {
        // A header, a note and a mark for an index, each with a character in it that is as the code itself.
        let header = b"\xd1\0\0\xff\xff\x0a\x4aa\xe1\xd1\xe1b\xff\x04\x06\xd1";
        let note = b"\xe2\0\0\x01\0\x01\0\x02\x01\xff\x0a\x4aa\xe1\xe2\xe1\xe2";
        let mark = b"\xea\xe1\xea\xe1\0\xea";
        for code in [&header[..], note, mark] {
            let whole = Code::Long(code[0], &code[1..code.len() - 1]);
            assert_eq!(all(&[code, b"c"].concat()), [whole, Code::Letters(b"c")]);
            // Without its end it goes by the bytes only.
            assert!(all(&code[..code.len() - 1])[0].len() < code.len() - 1);
        }
        // How long a code for the end of a page is differs.
        assert_eq!(all(b"\xdc\x44\0\0\0\0\0\0\xdc\x0c")[1], Code::Single(0x0c));
        // Many that do not end take no time.
        let many = [&b"\xd1\0\0\0\0\0\0"[..], &[0xe2, b'a'].repeat(500_000)].concat();
        assert!(codes(&many).count() > 1);
    }
}
