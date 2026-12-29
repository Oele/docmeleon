//! The codes of a text.
//!
//! A text is a row of bytes. Those of ASCII stand for themselves. Codes are one byte, or more, and then the last one is the same as the
//! first. Those from 0xc0 on have a length of their own, and those from 0xd0 on are groups, that say how long they are.

use std::collections::HashMap;
use std::rc::Rc;

/// The first byte of the longer codes, and of the groups.
const LONG: u8 = 0xc0;
const GROUP: u8 = 0xd0;

/// How long the longer codes are that are no groups, from end to end; 0 if there is no such code.
const LENGTHS: [u8; 16] = [5, 8, 7, 4, 0, 7, 10, 0, 0, 0, 0, 0, 7, 9, 7, 0];

/// Something in a text. Its data are what is between the first and the last of its bytes that say what it is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Code<'a> {
    /// Letters of ASCII.
    Letters(&'a [u8]),
    /// A code of one byte: below 0x20, or 0x7f to 0xbf.
    Single(u8),
    /// A longer code, 0xc0 to 0xcf.
    Fixed(u8, &'a [u8]),
    /// A code from 0xd0 on, which of those it is, and its data.
    Group(u8, u8, &'a [u8]),
    /// A byte that means nothing, or one that starts a code that does not end.
    Stray(u8),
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

/// The code around text that was taken out or put in, of which a file keeps the last changes so that they can be undone: what it is,
/// and by what its end is known.
const CHANGE: u8 = 0xcd;
const TAKEN_OUT: u8 = 0;
const END_OF_TAKEN_OUT: u8 = 1;

/// The codes of a text without what was taken out.
#[derive(Clone, Debug)]
pub(super) struct Kept<'a> {
    codes: Codes<'a>,
    /// Where text that was taken out ends, in the order of the text. More that was taken out at a time has the same mark.
    ends: Rc<HashMap<&'a [u8], Vec<usize>>>,
}

/// Those of this text. Without an end nothing was taken out.
pub(super) fn kept(text: &[u8]) -> Kept<'_> {
    let mut ends: HashMap<&[u8], Vec<usize>> = HashMap::new();
    for (at, code) in codes(text) {
        if let Code::Fixed(CHANGE, [END_OF_TAKEN_OUT, which @ ..]) = code {
            ends.entry(which).or_default().push(at);
        }
    }
    Kept { codes: codes(text), ends: Rc::new(ends) }
}

impl Kept<'_> {
    /// How much memory it takes besides the text.
    pub(super) fn memory(&self) -> usize {
        let of = |ends: &Vec<usize>| ends.capacity() * size_of::<usize>();
        // The map has some more places than it needs.
        2 * self.ends.len() * size_of::<(&[u8], Vec<usize>)>() + self.ends.values().map(of).sum::<usize>()
    }
}

impl<'a> Iterator for Kept<'a> {
    type Item = Code<'a>;

    fn next(&mut self) -> Option<Code<'a>> {
        loop {
            let (at, code) = self.codes.next()?;
            if let Code::Fixed(CHANGE, [TAKEN_OUT, which @ ..]) = code
                && let Some(ends) = self.ends.get(which)
                && let Some(&end) = ends.get(ends.partition_point(|&end| end < at))
            {
                self.codes.at = end;
                continue;
            }
            return Some(code);
        }
    }
}

/// The longer code that a text starts with, if it is whole, and how long it is.
fn long(text: &[u8]) -> Option<(usize, Code<'_>)> {
    let code = *text.first()?;
    if code < GROUP {
        let len = usize::from(LENGTHS[usize::from(code - LONG)]);
        let whole = text.get(..len)?;
        return (len > 0 && whole[len - 1] == code).then(|| (len, Code::Fixed(code, &whole[1..len - 1])));
    }
    let &[_, which, high, low] = text.first_chunk()?;
    // What comes after the length ends with that again, but not always if there are no data.
    let rest = text.get(4..4 + usize::from(u16::from_be_bytes([high, low])))?;
    let data = match rest {
        [data @ .., a, b, c, d] if [*a, *b, *c, *d] == [high, low, which, code] => data,
        [a, b] if [*a, *b] == [which, code] => &[],
        _ => return None,
    };
    Some((4 + rest.len(), Code::Group(code, which, data)))
}

impl<'a> Iterator for Codes<'a> {
    type Item = (usize, Code<'a>);

    fn next(&mut self) -> Option<(usize, Code<'a>)> {
        let (at, rest) = (self.at, &self.text[self.at..]);
        let (len, code) = match *rest.first()? {
            b' '..=b'~' => {
                let len = rest.iter().position(|byte| !(b' '..=b'~').contains(byte)).unwrap_or(rest.len());
                (len, Code::Letters(&rest[..len]))
            }
            0 => (1, Code::Stray(0)),
            byte @ ..LONG => (1, Code::Single(byte)),
            byte => long(rest).unwrap_or((1, Code::Stray(byte))),
        };
        self.at += len;
        Some((at, code))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codes_of_a_text() {
        let text =
            b"\xc3\x01\x01\xc3It\x80\xd1\x02\x00\x08\0\x0c\0\x0e\x00\x08\x02\xd1is\xdb\x00\x00\x02\x00\xdb\xdb\x00\x00\x04\x00\x04\x00\xdb\
            \xc6\0\0\0\0\0\0\0\0\xc6\0\xd1\x02\x00\x08";
        let expected = [
            (0, Code::Fixed(0xc3, b"\x01\x01")),
            (4, Code::Letters(b"It")),
            (6, Code::Single(0x80)),
            (7, Code::Group(0xd1, 2, b"\0\x0c\0\x0e")),
            (19, Code::Letters(b"is")),
            (21, Code::Group(0xdb, 0, b"")),
            (27, Code::Group(0xdb, 0, b"")),
            (35, Code::Fixed(0xc6, &[0; 8])),
            (45, Code::Stray(0)),
            (46, Code::Stray(0xd1)),
            (47, Code::Single(2)),
            (48, Code::Stray(0)),
            (49, Code::Single(8)),
        ];
        assert_eq!(codes(text).collect::<Vec<_>>(), expected);
    }

    #[test]
    fn codes_that_do_not_end() {
        // Lengths that are too short or too long, other ends, and codes that are not there.
        for text in [
            &b"\xd1\x02\x00\x01\x00\x02\xd1"[..],
            b"\xd1\x02\x00\x03\x00\x02\xd1",
            b"\xd1\x02\xff\xff\x00\x02\xd1",
            b"\xd1\x02\x00\x05\x00\x00\x04\x02\xd1",
            b"\xd1\x02\x00\x02\x01\xd1",
            b"\xc4\0\0\0\xc4",
            b"\xc3\x01\x01\xc1",
            b"\xc3",
        ] {
            assert_eq!(codes(text).next(), Some((0, Code::Stray(text[0]))));
            assert_eq!(codes(text).nth(1).map_or(1, |(at, _)| at), 1);
        }
    }
}
