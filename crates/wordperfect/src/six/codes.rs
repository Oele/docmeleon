//! The codes of a text.
//!
//! A text is a row of bytes. Letters of ASCII but for the space stand for themselves. Everything else is a code: of one byte, of a
//! fixed length, or a group with its length at both ends. The first byte of a longer code is its last byte as well.

/// How long the codes 0xf0 to 0xfe are, from end to end.
const FIXED: [usize; 15] = [4, 5, 3, 3, 3, 3, 4, 4, 4, 5, 5, 6, 6, 8, 8];

/// How much of a group is there without packets and data.
const BARE: usize = 10;

/// The function of the flags of a group that says that it has packets, and the one that says that it does nothing.
const HAS_PACKETS: u8 = 0x80;
const IS_IGNORED: u8 = 0x40;

/// Something in a text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Code<'a> {
    /// Letters of ASCII, from the exclamation mark to the tilde.
    Letters(&'a [u8]),
    /// A code of one byte: 0x01 to 0x20, which are letters with accents, or 0x80 to 0xcf.
    Single(u8),
    /// A code of a fixed length, 0xf0 to 0xfe, and its data.
    Fixed(u8, &'a [u8]),
    /// A code of a group.
    Group(Group<'a>),
    /// A byte that is none of these, or that starts a code that does not end where it says.
    Stray(u8),
}

/// A code of a group, 0xd0 to 0xef.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Group<'a> {
    /// The group.
    pub group: u8,
    /// Which one of the group.
    pub which: u8,
    /// How it goes with other codes. Whether it has packets is not among them here.
    pub flags: u8,
    /// The numbers of packets that go with it, two bytes each.
    pub packets: &'a [u8],
    /// Its data.
    pub data: &'a [u8],
    /// What WordPerfect worked out itself, and can do without.
    pub rest: &'a [u8],
}

impl Group<'_> {
    /// The number of one of its packets; 0 if it does not have so many.
    pub fn packet(&self, i: usize) -> u16 {
        self.packets.as_chunks::<2>().0.get(i).map_or(0, |&b| u16::from_le_bytes(b))
    }

    /// It is there, but does nothing.
    pub fn is_ignored(&self) -> bool {
        self.flags & IS_IGNORED != 0
    }

    fn len(&self) -> usize {
        BARE + usize::from(!self.packets.is_empty()) + self.packets.len() + self.data.len() + self.rest.len()
    }
}

impl Code<'_> {
    /// Puts the code after a text. `false`, and nothing, if a group is too long or has packets that are not whole, or the data of a
    /// code of a fixed length has another length.
    #[must_use]
    pub fn put(&self, text: &mut Vec<u8>) -> bool {
        match *self {
            Code::Letters(letters) => text.extend_from_slice(letters),
            Code::Single(byte) | Code::Stray(byte) => text.push(byte),
            Code::Fixed(code, data) => {
                if FIXED.get(usize::from(code).wrapping_sub(0xf0)) != Some(&(data.len() + 2)) {
                    return false;
                }
                text.push(code);
                text.extend_from_slice(data);
                text.push(code);
            }
            Code::Group(group) => {
                let count = group.packets.len() / 2;
                let (Ok(len), Ok(count)) = (u16::try_from(group.len()), u8::try_from(count)) else {
                    return false;
                };
                if !group.packets.len().is_multiple_of(2) {
                    return false;
                }
                text.extend([group.group, group.which]);
                text.extend(len.to_le_bytes());
                text.push(group.flags & !HAS_PACKETS | if count > 0 { HAS_PACKETS } else { 0 });
                if count > 0 {
                    text.push(count);
                    text.extend_from_slice(group.packets);
                }
                text.extend((group.data.len() as u16).to_le_bytes());
                text.extend_from_slice(group.data);
                text.extend_from_slice(group.rest);
                text.extend(len.to_le_bytes());
                text.push(group.group);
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
            Code::Group(group) => group.len(),
        }
    }

    /// Whether it is nothing: letters without any.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

/// The codes of a text, each with its place.
pub fn codes(text: &[u8]) -> Codes<'_> {
    Codes { text, at: 0 }
}

/// Goes through the codes of a text.
#[derive(Clone, Debug)]
pub struct Codes<'a> {
    text: &'a [u8],
    at: usize,
}

fn word(data: &[u8], at: usize) -> Option<usize> {
    data.get(at..at + 2).map(|b| usize::from(u16::from_le_bytes([b[0], b[1]])))
}

/// The group that a text starts with, if there is a whole one.
fn group(text: &[u8]) -> Option<Group<'_>> {
    let len = word(text, 2)?;
    let whole = text.get(..len).filter(|whole| whole.len() >= BARE && whole.last() == whole.first())?;
    // The length stands before the last byte again.
    let (body, _) = whole.split_at(len - 3);
    let flags = body[4];
    let (packets, body) = match flags & HAS_PACKETS {
        0 => (&[][..], &body[5..]),
        _ => {
            let (&count, rest) = body.get(5..)?.split_first()?;
            rest.split_at_checked(2 * usize::from(count))?
        }
    };
    let (data, rest) = body.get(2..)?.split_at_checked(word(body, 0)?)?;
    Some(Group { group: whole[0], which: whole[1], flags: flags & !HAS_PACKETS, packets, data, rest })
}

impl<'a> Iterator for Codes<'a> {
    type Item = (usize, Code<'a>);

    fn next(&mut self) -> Option<(usize, Code<'a>)> {
        let at = self.at;
        let rest = &self.text[at..];
        let &first = rest.first()?;
        let code = match first {
            0x21..=0x7e => {
                let len = rest.iter().position(|byte| !(0x21..=0x7e).contains(byte)).unwrap_or(rest.len());
                Code::Letters(&rest[..len])
            }
            0x01..=0x20 | 0x80..=0xcf => Code::Single(first),
            0xd0..=0xef => group(rest).map_or(Code::Stray(first), Code::Group),
            0xf0..=0xfe => match rest.get(..FIXED[usize::from(first - 0xf0)]) {
                Some([_, data @ .., last]) if *last == first => Code::Fixed(first, data),
                _ => Code::Stray(first),
            },
            0 | 0x7f | 0xff => Code::Stray(first),
        };
        // A count of packets without any is a byte that the code does not have.
        let len = match code {
            Code::Group(_) => word(rest, 2).unwrap_or(1),
            code => code.len(),
        };
        self.at += len;
        Some((at, code))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn takes_apart_and_puts_together() {
        let text = b"Hi\x80there\x1c\xf0\x1b\x06\xf0\xd4\x1a\x18\0\x87\x01\x02\0\x08\0ABCDEFGHxyz\x18\0\xd4\xd1\x02\x0b\0\0\x01\0\xff\x0b\0\xd1\xcc";
        let all: Vec<_> = codes(text).collect();
        let font =
            Group { group: 0xd4, which: 0x1a, flags: 7, packets: &[2, 0], data: b"ABCDEFGH", rest: b"xyz" };
        assert_eq!(all[0], (0, Code::Letters(b"Hi")));
        assert_eq!(all[4], (9, Code::Fixed(0xf0, &[0x1b, 6])));
        assert_eq!(all[5], (13, Code::Group(font)));
        assert_eq!(font.packet(0), 2);
        assert_eq!(font.packet(1), 0);
        assert_eq!(all.last(), Some(&(text.len() - 1, Code::Single(0xcc))));
        let mut again = Vec::new();
        assert!(all.iter().all(|(_, code)| code.put(&mut again)));
        assert_eq!(again, text);
    }

    #[test]
    fn damaged_codes_are_stray_bytes() {
        for text in
            [&b"\xd4\x1a\x18\0\x87"[..], b"\xd4\x1a\x0a\0\0\x09\0\x0a\0\xd4", b"\xf0\x1b\x06", b"\xff", b"\0"]
        {
            assert_eq!(codes(text).next(), Some((0, Code::Stray(text[0]))), "{text:02x?}");
        }
        assert!(!Code::Fixed(0xf0, &[1]).put(&mut Vec::new()));
        let long = vec![0; 0xffff];
        assert!(!Code::Group(Group { group: 0xd0, data: &long, ..Group::default() }).put(&mut Vec::new()));
    }
}
