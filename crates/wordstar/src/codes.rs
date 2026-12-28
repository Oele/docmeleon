//! What is in a text: letters, returns, print controls and sequences.

use crate::Version;

/// How a sequence starts and ends.
pub(crate) const SEQUENCE: u8 = 0x1d;
/// The end of the text.
pub(crate) const END: u8 = 0x1a;
/// Around the byte of a letter that is not in ASCII.
pub(crate) const LETTER_START: u8 = 0x1b;
pub(crate) const LETTER_END: u8 = 0x1c;
/// How long a sequence is besides its data: a byte at both ends, its length twice, and its kind.
pub(crate) const AROUND: usize = 7;

/// Something in a text.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Code<'a> {
    /// A letter of ASCII, 0x20 to 0x7f. The eighth bit, which version 4 and older set at the last letter of a word, is taken off.
    Letter(u8),
    /// A space that WordStar put in for a margin or to fill a line.
    SoftSpace,
    /// A character of the PC's set, whatever its byte.
    Extended(u8),
    /// A print control or another code below 0x20.
    Control(u8),
    /// A sequence of version 5 and later.
    Sequence {
        /// What it is.
        kind: u8,
        /// What is in it.
        data: &'a [u8],
    },
    /// The end of a line: a soft one only where a word did not fit any more.
    Return {
        /// WordStar put it in, and takes it out again.
        soft: bool,
    },
    /// The end of a line that the next one is printed over.
    Overprint,
    /// The start of a sequence that has no end.
    Damaged,
}

/// Goes through a text; see [`codes`].
#[derive(Clone, Debug)]
pub struct Codes<'a> {
    text: &'a [u8],
    at: usize,
    has_sequences: bool,
}

/// What is in a text of this version, each with its place, up to the end of the text.
pub fn codes(text: &[u8], version: Version) -> Codes<'_> {
    Codes { text, at: 0, has_sequences: version != Version::Old }
}

impl Codes<'_> {
    /// How far it went. The end of the text is not passed.
    pub fn place(&self) -> usize {
        self.at
    }
}

impl<'a> Iterator for Codes<'a> {
    type Item = (usize, Code<'a>);

    fn next(&mut self) -> Option<(usize, Code<'a>)> {
        let (at, rest) = (self.at, &self.text[self.at..]);
        let (code, length) = match *rest {
            [] | [END, ..] => return None,
            // Either may be marked as the last letter of a word.
            [LETTER_START | 0x9b, byte, LETTER_END | 0x9c, ..] => (Code::Extended(byte), 3),
            [SEQUENCE, ..] if self.has_sequences => match sequence(rest) {
                Some((kind, data)) => (Code::Sequence { kind, data }, data.len() + AROUND),
                None => (Code::Damaged, 1),
            },
            // The feed after a page's last line has the eighth bit too.
            [0x0d, b'\n' | 0x8a, ..] => (Code::Return { soft: false }, 2),
            [0x8d, b'\n' | 0x8a, ..] => (Code::Return { soft: true }, 2),
            [0x0d | 0x8d, ..] => (Code::Overprint, 1),
            [b'\n' | 0x8a, ..] => (Code::Return { soft: false }, 1),
            [0xa0, ..] => (Code::SoftSpace, 1),
            [byte, ..] => match byte & 0x7f {
                byte @ ..0x20 => (Code::Control(byte), 1),
                byte => (Code::Letter(byte), 1),
            },
        };
        self.at += length;
        Some((at, code))
    }
}

/// The kind and the data of the sequence at the start of these bytes, if it is whole: its length is the same at both ends.
pub(crate) fn sequence(data: &[u8]) -> Option<(u8, &[u8])> {
    let count = usize::from(u16::from_le_bytes([*data.get(1)?, *data.get(2)?]));
    let end = data.get(count..count + 3)?;
    let is_whole = count >= 4 && end[..2] == data[1..3] && end[2] == SEQUENCE;
    is_whole.then(|| (data[3], &data[4..count]))
}

/// Writes a sequence. Its data are at most [`MOST_DATA`] long.
pub(crate) fn put_sequence(kind: u8, data: &[u8], out: &mut Vec<u8>) {
    let count = (data.len().min(MOST_DATA) + 4) as u16;
    out.push(SEQUENCE);
    out.extend(count.to_le_bytes());
    out.push(kind);
    out.extend(&data[..data.len().min(MOST_DATA)]);
    out.extend(count.to_le_bytes());
    out.push(SEQUENCE);
}

/// How much data a sequence can have.
pub(crate) const MOST_DATA: usize = 0xffff - 4;

#[cfg(test)]
mod tests {
    use super::*;

    fn all(text: &[u8], version: Version) -> Vec<Code<'_>> {
        codes(text, version).map(|(_, code)| code).collect()
    }

    #[test]
    fn letters_returns_and_the_end() {
        use Code::*;
        let [hard, soft] = [false, true].map(|soft| Return { soft });
        assert_eq!(
            all(b"a\xe2 \xa0\x02\x1b\x82\x1c\x9b\xc9\x1c\x8d\n\r\n\x8d\x8a\r_\n\x1arest", Version::Old),
            [
                Letter(b'a'),
                Letter(b'b'),
                Letter(b' '),
                SoftSpace,
                Control(2),
                Extended(0x82),
                Extended(0xc9),
                soft,
                hard,
                soft,
                Overprint,
                Letter(b'_'),
                hard
            ]
        );
    }

    #[test]
    fn sequences_whole_and_not() {
        let mut text = Vec::new();
        put_sequence(1, &[4, 0x1a], &mut text);
        assert_eq!(text, [0x1d, 6, 0, 1, 4, 0x1a, 6, 0, 0x1d]);
        assert_eq!(all(&text, Version::V50), [Code::Sequence { kind: 1, data: &[4, 0x1a] }]);
        assert_eq!(all(&text, Version::Old)[0], Code::Control(0x1d));
        assert_eq!(all(&text[..8], Version::V50)[0], Code::Damaged);
        assert_eq!(all(&[0x1d], Version::V50), [Code::Damaged]);
        text.clear();
        put_sequence(3, &vec![1; 70_000], &mut text);
        assert_eq!(all(&text, Version::V50).len(), 1);
    }
}
