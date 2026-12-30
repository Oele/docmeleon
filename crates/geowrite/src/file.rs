//! The head of a file, and the blocks in it.

use docmeleon_core::Error;

/// How files begin since version 2 of the system, and before it.
const MAGIC: [u8; 4] = [0xc7, 0x45, 0xc1, 0x53];
const OLD_MAGIC: [u8; 4] = [0xc7, 0x45, 0xcf, 0x53];
/// The head, which the system reads. What comes after it is the blocks, and places are counted from there; in the old version from
/// where the file begins.
const HEAD: usize = 256;
const OLD_HEAD: usize = 200;

/// Four letters in the head say which program a document is of.
const GEOWRITE: &[u8] = b"WDAT";
/// The programs themselves have these.
const WRITER: &[u8] = b"WP00";
const OTHERS: [&[u8]; 3] = [b"DP00", b"GCAL", b"GFIL"];

/// A document that is made of blocks, and not a program or a font.
const DOCUMENT: u16 = 2;
const OLD_DOCUMENT: u16 = 1;
/// Bits of the head: its letters have two bytes, as in Japan.
const WIDE: u16 = 0x0400;

/// Where the word is that says how the blocks begin.
const BLOCKS_MAGIC: u16 = 0xadeb;
/// The block that has the list of all blocks says so in its first word.
const LIST_MAGIC: u16 = 0x00fb;
/// The list itself: where it begins in its block, and how long one line of it is.
const LIST: usize = 32;
const LINE: usize = 12;

/// Which document a file of PC/GEOS is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// One of GeoWrite.
    GeoWrite,
    /// One of GeoWrite from before version 2 of the system.
    Old,
    /// A drawing, a spreadsheet or a database of its other programs.
    Other,
}

impl Kind {
    /// What the bytes of a file are, if they are one of these.
    pub fn of(data: &[u8]) -> Option<Kind> {
        let (is_old, is_document, token) = match *data.first_chunk::<4>()? {
            MAGIC => (false, word(data, 40) == DOCUMENT, 56),
            OLD_MAGIC => (true, word(data, 4) == OLD_DOCUMENT, 20),
            _ => return None,
        };
        let letters = |at: usize| data.get(at..at + 4).unwrap_or_default();
        // What the document is, and after 6 bytes the program that made it.
        let (own, maker) = (letters(token), letters(token + 6));
        if !is_document {
            None
        } else if own == GEOWRITE {
            Some(if is_old { Kind::Old } else { Kind::GeoWrite })
        } else if maker == WRITER || OTHERS.contains(&maker) {
            Some(Kind::Other)
        } else {
            None
        }
    }
}

/// The word at a place, or 0 if there is none.
pub(crate) fn word(data: &[u8], at: usize) -> u16 {
    data.get(at..).and_then(|rest| rest.first_chunk()).map_or(0, |bytes| u16::from_le_bytes(*bytes))
}

/// The number of four bytes at a place, or 0 if there is none.
pub(crate) fn long(data: &[u8], at: usize) -> u32 {
    data.get(at..).and_then(|rest| rest.first_chunk()).map_or(0, |bytes| u32::from_le_bytes(*bytes))
}

/// A file as it is: its head and its blocks.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct File<'a> {
    data: &'a [u8],
    /// Where the bytes begin from which the places of blocks are counted.
    start: usize,
    /// The block with the list of blocks.
    list: &'a [u8],
}

impl<'a> File<'a> {
    /// Finds the head and the list of blocks.
    pub fn parse(data: &'a [u8]) -> Result<File<'a>, Error> {
        let (head, start) = match Kind::of(data) {
            None => return Err(Error::NotThisFormat),
            Some(Kind::Other) => return Err(Error::NoText),
            Some(Kind::Old) => (OLD_HEAD, 0),
            Some(Kind::GeoWrite) => {
                if data.get(204..212).is_some_and(|password| password != [0; 8]) {
                    return Err(Error::Protected);
                }
                if word(data, 42) & WIDE != 0 {
                    return Err(Error::UnsupportedVersion);
                }
                (HEAD, HEAD)
            }
        };
        let blocks = data.get(head..).unwrap_or_default();
        let (len, at) = (usize::from(word(blocks, 2)), long(blocks, 4) as usize);
        let list = data[start.min(data.len())..].get(at..);
        let list = list.map(|rest| &rest[..len.min(rest.len())]).unwrap_or_default();
        if word(blocks, 0) != BLOCKS_MAGIC || word(list, 0) != LIST_MAGIC {
            return Err(Error::NotThisFormat);
        }
        Ok(File { data, start, list })
    }

    /// Whether it is from before version 2 of the system.
    pub fn is_old(&self) -> bool {
        self.start == 0
    }

    /// The name of the document on the screen of the system, in the letters of the system.
    pub fn name(&self) -> &'a [u8] {
        self.letters(if self.is_old() { 32 } else { 4 }, 36)
    }

    /// What its user wrote about it.
    pub fn notes(&self) -> &'a [u8] {
        self.letters(68, 100)
    }

    fn letters(&self, at: usize, len: usize) -> &'a [u8] {
        let all = self.data.get(at..at + len).unwrap_or_default();
        all.split(|&byte| byte == 0).next().unwrap_or_default()
    }

    /// The day and the time that it was made, in the words of the system; 0 if the file does not say it.
    pub fn made(&self) -> [u16; 2] {
        if self.is_old() { [0; 2] } else { [word(self.data, 200), word(self.data, 202)] }
    }

    /// The number of the block where the document begins.
    pub fn map(&self) -> u16 {
        word(self.list, 20)
    }

    /// The bytes of the block with a number.
    pub fn block(&self, number: u16) -> Option<&'a [u8]> {
        let number = usize::from(number);
        if number < LIST || !(number - LIST).is_multiple_of(LINE) {
            return None;
        }
        let line = self.list.get(number..number + LINE)?;
        // Free ones are even. The bit 0x10 of the next byte is for blocks that are packed: no program is known that did it.
        if line[2] & 1 == 0 || line[3] & 0x10 != 0 {
            return None;
        }
        let (len, at) = (usize::from(word(line, 6)), long(line, 8) as usize);
        self.data[self.start..].get(at..)?.get(..len)
    }

    /// The number of a block by its place in the list.
    pub(crate) fn number(place: u16) -> u16 {
        place.saturating_mul(LINE as u16).saturating_add(LIST as u16)
    }
}
