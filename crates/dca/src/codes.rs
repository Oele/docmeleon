//! The codes between the letters of a text.

/// A part of a text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Code<'a> {
    /// Letters: bytes from 40 on.
    Letters(&'a [u8]),
    /// A code of one byte, below 40.
    Byte(u8),
    /// A code of more bytes: its class and its type, and what it says beside that.
    Long([u8; 2], &'a [u8]),
}

/// The byte that a longer code begins with. After it come its class, its length from there on, and its type.
const LONG: u8 = 0x2b;

pub(crate) struct Codes<'a> {
    data: &'a [u8],
    at: usize,
}

impl<'a> Codes<'a> {
    pub(crate) fn new(data: &'a [u8]) -> Codes<'a> {
        Codes { data, at: 0 }
    }
}

/// Each part, and where it begins.
impl<'a> Iterator for Codes<'a> {
    type Item = (usize, Code<'a>);

    fn next(&mut self) -> Option<(usize, Code<'a>)> {
        let (start, rest) = (self.at, &self.data[self.at..]);
        let (code, length) = match *rest.first()? {
            0x40.. => {
                let count = rest.iter().take_while(|&&byte| byte >= 0x40).count();
                (Code::Letters(&rest[..count]), count)
            }
            LONG if rest.len() >= 4 && rest[2] >= 2 => {
                let end = rest.len().min(2 + usize::from(rest[2]));
                (Code::Long([rest[1], rest[3]], &rest[4..end.max(4)]), end.max(4))
            }
            byte => (Code::Byte(byte), 1),
        };
        self.at += length;
        Some((start, code))
    }
}

/// What a code or a field says in parts that begin with their length and their number.
pub(crate) fn parts(data: &[u8]) -> impl Iterator<Item = (u8, &[u8])> {
    let mut rest = data;
    std::iter::from_fn(move || {
        let (&[length, number], _) = rest.split_first_chunk::<2>()?;
        let length = usize::from(length);
        let part = rest.get(2..length)?;
        rest = &rest[length..];
        Some((number, part))
    })
}

/// Two bytes at a place, as a number.
pub(crate) fn word(data: &[u8], at: usize) -> Option<u16> {
    data.get(at..at + 2).map(|bytes| u16::from_be_bytes([bytes[0], bytes[1]]))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codes_and_letters() {
        let data =
            b"\xc1\xc2\x06\x2b\xd4\x03\x0a\x01\x00\xc3\x2b\xd1\x02\x8e\x2b\x00\x01\x40\x2b\xd1\x09\x05\x01";
        let all: Vec<_> = Codes::new(data).collect();
        assert_eq!(
            all,
            [
                (0, Code::Letters(b"\xc1\xc2")),
                (2, Code::Byte(6)),
                (3, Code::Long([0xd4, 0x0a], &[1])),
                (8, Code::Byte(0)),
                (9, Code::Letters(b"\xc3")),
                (10, Code::Long([0xd1, 0x8e], &[])),
                (14, Code::Byte(LONG)),
                (15, Code::Byte(0)),
                (16, Code::Byte(1)),
                (17, Code::Letters(b"\x40")),
                (18, Code::Long([0xd1, 0x05], &[1])),
            ]
        );
    }

    #[test]
    fn numbered_parts() {
        let all: Vec<_> = parts(&[3, 5, 1, 2, 9, 4, 7, 0xf1, 0xf2, 9, 1, 1]).collect();
        assert_eq!(all, [(5, &[1][..]), (9, &[]), (7, &[0xf1, 0xf2])]);
    }
}
