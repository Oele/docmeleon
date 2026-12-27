//! The codes of a text.
//!
//! A text is a row of bytes. Letters of ASCII stand for themselves. Everything else is a code: of one byte, of a fixed length, or a
//! group with its length at both ends. The first byte of a longer code is its last byte as well, so that a program can read
//! backwards too.

/// How long the codes 0xc0 to 0xcf are, from end to end.
const FIXED: [usize; 16] = [4, 9, 11, 3, 3, 5, 6, 7, 4, 5, 6, 6, 8, 10, 10, 12];

/// The most data that a group can have.
pub const MOST_DATA: usize = 0xffff - 4;

/// Something in a text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Code<'a> {
    /// Letters of ASCII, from the space to the tilde.
    Letters(&'a [u8]),
    /// A code of one byte: below 0x20, or 0x80 to 0xbf.
    Single(u8),
    /// A code of a fixed length, 0xc0 to 0xcf, and its data.
    Fixed(u8, &'a [u8]),
    /// A code of a group, 0xd0 to 0xfe: the group, which one of the group, and its data.
    Group(u8, u8, &'a [u8]),
    /// A byte that is none of these, or that starts a code that does not end where it says.
    Stray(u8),
}

impl Code<'_> {
    /// Puts the code after a text. `false`, and nothing, if a group has more than [`MOST_DATA`], or the data of a code of a fixed
    /// length has another length.
    #[must_use]
    pub fn put(&self, text: &mut Vec<u8>) -> bool {
        match *self {
            Code::Letters(letters) => text.extend_from_slice(letters),
            Code::Single(byte) | Code::Stray(byte) => text.push(byte),
            Code::Fixed(code, data) => {
                if FIXED.get(usize::from(code).wrapping_sub(0xc0)) != Some(&(data.len() + 2)) {
                    return false;
                }
                text.push(code);
                text.extend_from_slice(data);
                text.push(code);
            }
            Code::Group(group, which, data) => {
                let Some(len) = u16::try_from(data.len() + 4).ok() else { return false };
                text.extend([group, which]);
                text.extend(len.to_le_bytes());
                text.extend_from_slice(data);
                text.extend(len.to_le_bytes());
                text.extend([which, group]);
            }
        }
        true
    }

    /// How many bytes it is in a file.
    pub fn len(&self) -> usize {
        match self {
            Code::Letters(letters) => letters.len(),
            Code::Single(_) | Code::Stray(_) => 1,
            Code::Fixed(_, data) => data.len() + 2,
            Code::Group(_, _, data) => data.len() + 8,
        }
    }

    /// Whether it is nothing, which only letters can be.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

/// The codes of a text, each with its place.
pub fn codes(text: &[u8]) -> Codes<'_> {
    Codes { text, at: 0 }
}

/// What [`codes`] gives.
#[derive(Clone, Debug)]
pub struct Codes<'a> {
    text: &'a [u8],
    at: usize,
}

fn is_letter(byte: u8) -> bool {
    matches!(byte, b' '..=b'~')
}

/// The code that a text starts with, if it is one of more than a byte.
fn long(text: &[u8]) -> Option<Code<'_>> {
    let first = *text.first()?;
    if let Some(&len) = FIXED.get(usize::from(first).wrapping_sub(0xc0)) {
        let code = text.get(..len)?;
        return (code[len - 1] == first).then(|| Code::Fixed(first, &code[1..len - 1]));
    }
    let head = text.get(..4)?;
    let len = usize::from(u16::from_le_bytes([head[2], head[3]]));
    // The length counts the four bytes at the end.
    let code = text.get(..len.checked_add(4)?).filter(|_| len >= 4)?;
    let end = &code[len..];
    // The second length may be damaged, but text is never taken for a code by chance.
    let is_whole = end[2..] == [head[1], first];
    is_whole.then(|| Code::Group(first, head[1], &code[4..len]))
}

impl<'a> Iterator for Codes<'a> {
    type Item = (usize, Code<'a>);

    fn next(&mut self) -> Option<(usize, Code<'a>)> {
        let (at, rest) = (self.at, &self.text[self.at..]);
        let first = *rest.first()?;
        let code = match first {
            b' '..=b'~' => {
                let len = rest.iter().position(|&byte| !is_letter(byte)).unwrap_or(rest.len());
                Code::Letters(&rest[..len])
            }
            1..0x20 | 0x80..0xc0 => Code::Single(first),
            0 | 0x7f | 0xff => Code::Stray(first),
            _ => long(rest).unwrap_or(Code::Stray(first)),
        };
        self.at += code.len();
        Some((at, code))
    }
}

/// Whether there is something to see in a text, or a line that ends: other codes only say how things look.
pub(crate) fn shows(text: &[u8]) -> bool {
    codes(text).any(|(_, code)| match code {
        Code::Letters(_) | Code::Single(_) => true,
        Code::Fixed(code, _) => code <= 0xc2,
        Code::Group(group, ..) => (0xd8..=0xde).contains(&group) && !matches!(group, 0xd9 | 0xdb),
        _ => false,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn all(text: &[u8]) -> Vec<Code<'_>> {
        codes(text).map(|(_, code)| code).collect()
    }

    #[test]
    fn every_kind() {
        let text = b"Hi\x0a\xc3\x0c\xc3!\xd0\x06\x06\x00\x01\x00\x06\x00\x06\xd0\xa9\xc0\x17\x01\xc0";
        let expected = [
            Code::Letters(b"Hi"),
            Code::Single(0x0a),
            Code::Fixed(0xc3, &[12]),
            Code::Letters(b"!"),
            Code::Group(0xd0, 6, &[1, 0]),
            Code::Single(0xa9),
            Code::Fixed(0xc0, &[0x17, 1]),
        ];
        assert_eq!(all(text), expected);
        let mut again = Vec::new();
        assert!(expected.iter().all(|code| code.put(&mut again)));
        assert_eq!(again, text);
        assert_eq!(codes(text).map(|(at, _)| at).collect::<Vec<_>>(), [0, 2, 3, 6, 7, 17, 18]);
    }

    #[test]
    fn a_code_that_does_not_end_costs_one_byte() {
        assert_eq!(all(b"\xc3\x0c"), [Code::Stray(0xc3), Code::Single(0x0c)]);
        assert_eq!(
            all(b"\xda s\x0aab"),
            [Code::Stray(0xda), Code::Letters(b" s"), Code::Single(0x0a), Code::Letters(b"ab")]
        );
        // The length is below the least there is.
        assert_eq!(all(b"\xd0\x20\x20\x00\xd0")[0], Code::Stray(0xd0));
        // Only the second length is wrong.
        assert_eq!(all(b"\xd0\x06\x05\x00\x01\x07\x00\x06\xd0"), [Code::Group(0xd0, 6, &[1])]);
        assert_eq!(all(&[0, 0x7f, 0xff]), [Code::Stray(0), Code::Stray(0x7f), Code::Stray(0xff)]);
    }

    #[test]
    fn what_does_not_fit_is_not_put() {
        let mut text = Vec::new();
        assert!(!Code::Fixed(0xc3, &[1, 2]).put(&mut text));
        assert!(!Code::Fixed(0xd3, &[1]).put(&mut text));
        assert!(!Code::Group(0xd9, 2, &vec![0; MOST_DATA + 1]).put(&mut text));
        assert!(text.is_empty());
        assert!(Code::Group(0xd9, 2, &vec![0; MOST_DATA]).put(&mut text));
        assert_eq!(text.len(), 0xffff + 4);
        assert_eq!(all(&text).len(), 1);
    }
}
