//! The head of the main stream, which says where everything is ([MS-DOC] 2.5).

use docmeleon_core::Error;

use crate::bytes::{long, word};
use crate::old::early;

/// Places in the list of a file's tables ([MS-DOC] 2.5.6), counted from 0.
pub(crate) mod table {
    pub(crate) const STYLES: usize = 1;
    pub(crate) const FOOTNOTES: usize = 2;
    pub(crate) const FOOTNOTE_TEXTS: usize = 3;
    pub(crate) const SECTIONS: usize = 6;
    pub(crate) const BANDS: usize = 11;
    pub(crate) const CHARS: usize = 12;
    pub(crate) const PARAS: usize = 13;
    pub(crate) const FONTS: usize = 15;
    pub(crate) const FIELDS: usize = 16;
    pub(crate) const FIELDS_IN_BANDS: usize = 17;
    pub(crate) const FIELDS_IN_FOOTNOTES: usize = 18;
    pub(crate) const PLACE_NAMES: usize = 21;
    pub(crate) const PLACE_STARTS: usize = 22;
    pub(crate) const PLACE_ENDS: usize = 23;
    pub(crate) const SETTINGS: usize = 31;
    pub(crate) const PIECES: usize = 33;
    /// Drawings of Word 6 and 95. Later files have nothing here.
    pub(crate) const OLD_DRAWINGS: usize = 38;
    pub(crate) const OLD_DRAWINGS_IN_BANDS: usize = 39;
    pub(crate) const SHAPES: usize = 40;
    pub(crate) const SHAPES_IN_BANDS: usize = 41;
    pub(crate) const ENDNOTES: usize = 46;
    pub(crate) const ENDNOTE_TEXTS: usize = 47;
    pub(crate) const FIELDS_IN_ENDNOTES: usize = 48;
    pub(crate) const FIELDS_IN_BOXES: usize = 57;
    pub(crate) const FIELDS_IN_BOXES_IN_BANDS: usize = 59;
    pub(crate) const DRAWINGS: usize = 50;
    pub(crate) const BOXES: usize = 56;
    pub(crate) const BOXES_IN_BANDS: usize = 58;
    pub(crate) const LISTS: usize = 73;
    pub(crate) const OVERRIDES: usize = 74;
}

/// The parts of the text, in the order in which they come after each other.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Part {
    Main = 0,
    Footnotes = 1,
    Bands = 2,
    // Macros are 3, and comments 4.
    Endnotes = 5,
    Boxes = 6,
    BoxesInBands = 7,
}

/// The first two bytes of a file of Word 97 and later.
pub(crate) const MARK: u16 = 0xa5ec;
/// Those of Word 6 and 95, and of these in the Far East.
pub(crate) const OLD_MARKS: [u16; 3] = [0xa5dc, 0xa697, 0xa699];
/// Those of a version before that, of which nothing is known.
pub(crate) const OTHER_MARK: u16 = 0xa59c;
/// The flag for text with two bytes for each character in these.
pub(crate) const OLD_EAST: u16 = 0x1000;
/// The versions of Word 6 and 95.
const OLD: std::ops::RangeInclusive<u16> = 100..=105;
/// The version that Word 97 has, and that later ones keep here.
pub(crate) const WORD_97: u16 = 0xc1;
/// Of this version on sections say themselves how notes are numbered, and rows have another word for being kept together.
pub(crate) const WORD_2002: u16 = 0x101;

/// This version knows more ways to lay out a page as older ones did.
pub(crate) const WORD_2007: u16 = 0x112;

/// The formats that files of Word have had, as far as their tables are made in other ways.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Kind {
    /// Word 3 for the Macintosh.
    Mac3,
    /// Word 4 and 5 there.
    Mac,
    /// Word 1 for Windows.
    Windows1,
    Windows2,
    /// Word 6 and 95.
    Word6,
    #[default]
    Word97,
}

impl Kind {
    pub(crate) fn is_of_mac(self) -> bool {
        matches!(self, Kind::Mac3 | Kind::Mac)
    }

    /// Whether it is one of before Word 6, whose files are no OLE files.
    pub(crate) fn is_early(self) -> bool {
        !matches!(self, Kind::Word6 | Kind::Word97)
    }
}

/// The head of the main stream.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Fib {
    pub(crate) kind: Kind,
    /// The version: 3 for Word 3 for the Macintosh, 0x1C for Word 4 there and 0x23 for Word 5; 0x21 for Word 1 for Windows and 0x2D
    /// for Word 2; 101 for Word 6, 104 for Word 95, 0xC1 for Word 97, 0xD9 for 2000, 0x101 for 2002, 0x10C for 2003 and 0x112 for 2007.
    pub version: u16,
    /// Sixteen things that are so or not, such as whether the file was saved fast.
    pub flags: u16,
    /// How many characters the parts of the text have: the main text, footnotes, headers and footers, macros, comments, endnotes,
    /// text boxes, and text boxes in headers and footers.
    pub lengths: [u32; 8],
    /// Where the tables are in the table stream, and how long they are. Files before Word 97 have no such stream: see
    /// [`Records`](crate::Records).
    pub tables: Vec<(u32, u32)>,
}

impl Fib {
    /// Reads the head.
    pub fn read(main: &[u8]) -> Result<Fib, Error> {
        if early::is_early(main) {
            return early::fib(main);
        }
        let mark = word(main, 0).unwrap_or(0);
        let is_old = OLD_MARKS.contains(&mark);
        if !is_old && !matches!(mark, MARK | OTHER_MARK) {
            return Err(Error::NotThisFormat);
        }
        let first = word(main, 2).unwrap_or(0);
        if !(if is_old { OLD.contains(&first) } else { mark == MARK && first >= 0xae }) {
            return Err(Error::UnsupportedVersion);
        }
        let flags = word(main, 10).ok_or(Error::NotThisFormat)?;
        if flags & 0x0100 != 0 {
            return Err(Error::Protected);
        }
        if is_old {
            let length = |k: usize| long(main, 0x34 + 4 * k).filter(|&n| n < 0x8000_0000).unwrap_or(0);
            let lengths = [0, 1, 2, 3, 4, 5, 6, 7].map(length);
            let tables = crate::old::tables(main);
            return Ok(Fib { kind: Kind::Word6, version: first, flags, lengths, tables });
        }
        // Three lists of numbers, each with its length before it.
        let words = usize::from(word(main, 32).unwrap_or(14));
        let longs_at = 34 + 2 * words;
        let longs = usize::from(word(main, longs_at).unwrap_or(22));
        let length = |k: usize| long(main, longs_at + 2 + 4 * k).filter(|&n| n < 0x8000_0000).unwrap_or(0);
        let tables_at = longs_at + 2 + 4 * longs;
        let count = usize::from(word(main, tables_at).unwrap_or(0));
        let pair = |k: usize| Some((long(main, tables_at + 2 + 8 * k)?, long(main, tables_at + 6 + 8 * k)?));
        let tables: Vec<(u32, u32)> = (0..count.min(1000)).map_while(pair).collect();
        let after = tables_at + 2 + 8 * count;
        let later = word(main, after).filter(|&n| n > 0).and_then(|_| word(main, after + 2));
        Ok(Fib {
            kind: Kind::Word97,
            version: later.unwrap_or(first),
            flags,
            lengths: [3, 4, 5, 6, 7, 8, 9, 10].map(length),
            tables,
        })
    }

    /// Reads the head of a stream in an OLE file. Word had none before Word 6.
    pub(crate) fn read_in_ole(main: &[u8]) -> Result<Fib, Error> {
        Fib::read(main).and_then(|fib| if fib.is_early() { Err(Error::UnsupportedVersion) } else { Ok(fib) })
    }

    /// Whether it is a file of a version before Word 97.
    pub fn is_old(&self) -> bool {
        self.kind != Kind::Word97
    }

    /// Whether it is a file of Word 3, 4 or 5 for the Macintosh.
    pub fn is_of_mac(&self) -> bool {
        self.kind.is_of_mac()
    }

    /// Whether it is a file of a version before Word 6. All of it is one stream.
    pub fn is_early(&self) -> bool {
        self.kind.is_early()
    }

    /// Whether the tables are in the stream "1Table" and not in "0Table".
    pub fn is_in_first(&self) -> bool {
        self.flags & 0x0200 != 0
    }

    /// Whether it was saved fast: changes were put behind the text that was there.
    pub fn is_fast(&self) -> bool {
        self.flags & 0x0004 != 0
    }

    /// Where a table is, and how long.
    pub(crate) fn table(&self, which: usize) -> (usize, usize) {
        self.tables.get(which).map_or((0, 0), |&(at, len)| (at as usize, len as usize))
    }

    /// Where a part of the text starts, and where it ends.
    pub(crate) fn part(&self, part: Part) -> (u32, u32) {
        let at = part as usize;
        let start = self.lengths[..at].iter().fold(0_u32, |sum, &n| sum.saturating_add(n));
        (start, start.saturating_add(self.lengths[at]))
    }
}
