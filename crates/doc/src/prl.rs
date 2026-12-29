//! What a file says of text, paragraphs, tables and sections: a row of single changes, each with a code that says what it changes and
//! how long it is ([MS-DOC] 2.2.5 and 2.6).

use crate::bytes::{long, short, word};

/// One change: a code, and what it is changed to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Prl<'a> {
    /// What is changed.
    pub code: u16,
    /// To what; without the length that some have before it.
    pub operand: &'a [u8],
}

impl Prl<'_> {
    pub(crate) fn byte(&self) -> u8 {
        self.operand.first().copied().unwrap_or(0)
    }

    pub(crate) fn word(&self) -> u16 {
        word(self.operand, 0).unwrap_or(0)
    }

    pub(crate) fn short(&self) -> i16 {
        short(self.operand, 0).unwrap_or(0)
    }

    pub(crate) fn long(&self) -> u32 {
        long(self.operand, 0).unwrap_or(0)
    }

    /// Whether it says something of characters.
    pub(crate) fn is_of_chars(&self) -> bool {
        self.code >> 10 & 7 == 2
    }
}

/// How a paragraph is numbered in files of Word 6 and 95. [MS-DOC] has this code, and later files do not use it.
pub(crate) const OLD_NUMBER: u16 = 0xc63e;

/// The table of a row's cells has a length of two bytes.
const CELLS: u16 = 0xd608;
/// Tab stops can say that their length is to be counted.
const TABS: u16 = 0xc615;

/// Takes a row of changes apart, up to its end or to something that is no change.
pub fn prls(bytes: &[u8]) -> impl Iterator<Item = Prl<'_>> + Clone {
    let mut bytes = bytes;
    std::iter::from_fn(move || {
        let code = word(bytes, 0)?;
        let rest = &bytes[2..];
        let (from, len) = match code >> 13 {
            0 | 1 => (0, 1),
            2 | 4 | 5 => (0, 2),
            3 => (0, 4),
            7 => (0, 3),
            _ if code == CELLS => (2, usize::from(word(rest, 0)?).saturating_sub(1)),
            _ => match *rest.first()? {
                255 if code == TABS => {
                    let gone = usize::from(*rest.get(1)?);
                    let new = usize::from(*rest.get(2 + 4 * gone)?);
                    (1, 2 + 4 * gone + 3 * new)
                }
                len => (1, usize::from(len)),
            },
        };
        let operand = rest.get(from..from + len)?;
        bytes = &rest[from + len..];
        Some(Prl { code, operand })
    })
}

/// What the short form of a change in the table of pieces says ([MS-DOC] 2.9.215): the codes by their numbers there.
pub(crate) fn short_code(number: u16) -> Option<u16> {
    Some(match number {
        0x04 => 0x2602,
        0x05 => 0x2461,
        0x07 => 0x2405,
        0x08 => 0x2406,
        0x09 => 0x2407,
        0x0c => 0x260a,
        0x0e => 0x240c,
        0x18 => 0x2416,
        0x19 => 0x2417,
        0x1d => 0x261b,
        0x25 => 0x2423,
        0x2c => 0x242a,
        0x32 => 0x2430,
        0x33 => 0x2431,
        0x41 => 0x0800,
        0x42 => 0x0801,
        0x43 => 0x0802,
        0x47 => 0x0806,
        0x4b => 0x080a,
        0x4d => 0x2a0c,
        0x4e => 0x0858,
        0x4f => 0x2859,
        0x50 => 0x0811,
        0x51 => 0x0818,
        0x53 => 0x2a33,
        0x55 => 0x0835,
        0x56 => 0x0836,
        0x57 => 0x0837,
        0x58 => 0x0838,
        0x59 => 0x0839,
        0x5a => 0x083a,
        0x5b => 0x083b,
        0x5c => 0x083c,
        0x5e => 0x2a3e,
        0x62 => 0x2a42,
        0x68 => 0x2a48,
        0x73 => 0x2a53,
        0x74 => 0x0854,
        0x75 => 0x0855,
        0x76 => 0x0856,
        0x78 => 0x2640,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lengths() {
        let bytes = [
            &[0x35, 0x08, 1][..],
            &[0x43, 0x4a, 24, 0],
            &[0x70, 0x68, 1, 2, 3, 0],
            &[0x0d, 0xc6, 2, 0, 0],
            &[0x15, 0xc6, 255, 1, 1, 0, 2, 0, 1, 9, 9, 0],
            &[0x08, 0xd6, 4, 0, 7, 8, 9],
            &[0x21, 0x76, 1, 2, 3, 4],
            &[0x03, 0xf2, 1, 2, 3],
            // The last one is cut off.
            &[0x43, 0x4a, 24],
        ]
        .concat();
        let found: Vec<(u16, usize)> = prls(&bytes).map(|prl| (prl.code, prl.operand.len())).collect();
        let expected = [
            (0x0835, 1),
            (0x4a43, 2),
            (0x6870, 4),
            (0xc60d, 2),
            (0xc615, 9),
            (0xd608, 3),
            (0x7621, 4),
            (0xf203, 3),
        ];
        assert_eq!(found, expected);
    }
}
