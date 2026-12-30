//! The head of a file, and its blocks.

use std::borrow::Cow;

use docmeleon_core::{Budget, Error};

use crate::pack;

/// What a file begins with, and the versions that were seen.
const START: &[u8] = b"FFFFIIII";
const VERSION: usize = 8;
const VERSIONS: std::ops::RangeInclusive<u16> = 7..=8;
/// Where the things of the head are.
const MAIN: usize = 0x14;
const AUTHOR: usize = 0x1a;
const EDITOR: usize = 0x42;
const NAME_LEN: usize = 32;
const HEAD_LEN: usize = 0x6a;
/// What a block begins with, and how much stands before its data.
const MARK: &[u8] = &[0x5a, 0xfe, 0xf0, 0x0d];
const BLOCK_HEAD: usize = 20;
/// A flag of a block: it is packed with a table of strings. The others have runs of the same byte.
const HAS_STRINGS: u16 = 0x4000;

/// A file of JustWrite.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct File<'a> {
    data: Cow<'a, [u8]>,
}

/// When something was.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Moment {
    /// The year.
    pub year: u16,
    /// The month, from 1 on, and the day in it.
    pub month: u8,
    /// See `month`.
    pub day: u8,
    /// The hour, from 0 on, and the minute in it.
    pub hour: u8,
    /// See `hour`.
    pub minute: u8,
}

/// What the head of a file says. Names are in the set of Windows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Head<'a> {
    /// The version of the format: 7 or 8.
    pub version: u16,
    /// The number of the document that is the main text.
    pub main: u16,
    /// Who made it, and when.
    pub author: &'a [u8],
    /// See `author`.
    pub made: Moment,
    /// Who saved it last, and when.
    pub editor: &'a [u8],
    /// See `editor`.
    pub saved: Moment,
}

/// A block of a file.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Block<'a> {
    /// Where it begins in the file.
    pub place: usize,
    /// What it is: two numbers.
    pub kind: (u8, u8),
    /// The number of what it belongs to.
    pub owner: u16,
    /// Its own number among the blocks of that kind and that owner.
    pub number: u16,
    /// How it is packed, and more.
    pub flags: u16,
    /// How long its data is when unpacked.
    pub len: usize,
    /// Its data as it is in the file.
    pub packed: &'a [u8],
    /// Where the next block should be there is none.
    pub is_cut_off: bool,
}

/// Whether the bytes are those of a file of JustWrite.
pub fn is_just_write(data: &[u8]) -> bool {
    data.starts_with(START)
}

pub(crate) fn word(data: &[u8], at: usize) -> u16 {
    data.get(at..).and_then(|rest| rest.first_chunk()).map_or(0, |bytes| u16::from_le_bytes(*bytes))
}

pub(crate) fn long(data: &[u8], at: usize) -> u32 {
    data.get(at..).and_then(|rest| rest.first_chunk()).map_or(0, |bytes| u32::from_le_bytes(*bytes))
}

/// What is before the first 0 in a place of this length.
pub(crate) fn name(data: &[u8], at: usize, len: usize) -> &[u8] {
    let rest = data.get(at..).unwrap_or_default();
    rest[..len.min(rest.len())].split(|&byte| byte == 0).next().unwrap_or_default().trim_ascii()
}

impl Moment {
    /// Between the day and the hour is the day of the week, and behind the minute the second.
    fn at(data: &[u8], at: usize) -> Moment {
        let byte = |place: usize| data.get(at + place).copied().unwrap_or_default();
        Moment { year: word(data, at), month: byte(2), day: byte(3), hour: byte(5), minute: byte(6) }
    }
}

impl<'a> File<'a> {
    /// Takes the bytes of a file.
    pub fn parse(data: &'a [u8]) -> Result<File<'a>, Error> {
        if !is_just_write(data) {
            Err(Error::NotThisFormat)
        } else if data.len() > VERSION + 1 && !VERSIONS.contains(&word(data, VERSION)) {
            Err(Error::UnsupportedVersion)
        } else {
            Ok(File { data: data.into() })
        }
    }

    /// The bytes of the file.
    pub fn to_bytes(&self) -> &[u8] {
        &self.data
    }

    /// The same without the bytes that it was read from.
    pub fn into_owned(self) -> File<'static> {
        File { data: self.data.into_owned().into() }
    }

    /// The head.
    pub fn head(&self) -> Head<'_> {
        let data = &self.data;
        Head {
            version: word(data, VERSION),
            main: word(data, MAIN),
            author: name(data, AUTHOR, NAME_LEN),
            made: Moment::at(data, AUTHOR + NAME_LEN),
            editor: name(data, EDITOR, NAME_LEN),
            saved: Moment::at(data, EDITOR + NAME_LEN),
        }
    }

    /// The blocks, in the order of the file. Where one does not say where the next is, that is looked for.
    pub fn blocks(&self) -> impl Iterator<Item = Block<'_>> {
        let data = &self.data[..];
        let mut next = find(data, HEAD_LEN.min(data.len()));
        std::iter::from_fn(move || {
            let place = next?;
            let head = &data[place..];
            let said = long(head, 4) as usize;
            let from = data.len().min(place + BLOCK_HEAD);
            let is_there = said >= from && data.get(said..).is_some_and(|rest| rest.starts_with(MARK));
            next = match said {
                0 => None,
                _ if is_there => Some(said),
                _ => find(data, from),
            };
            Some(Block {
                place,
                kind: (byte(head, 8), byte(head, 9)),
                owner: word(head, 10),
                flags: word(head, 12),
                number: word(head, 14),
                len: long(head, 16) as usize,
                packed: &data[from..next.unwrap_or(data.len())],
                is_cut_off: said != 0 && !is_there,
            })
        })
    }
}

fn byte(data: &[u8], at: usize) -> u8 {
    data.get(at).copied().unwrap_or_default()
}

fn find(data: &[u8], from: usize) -> Option<usize> {
    Some(from + data[from..].windows(MARK.len()).position(|four| four == MARK)?)
}

impl Block<'_> {
    /// Its data, unpacked: as much of it as there is.
    pub fn unpack(&self, budget: &mut Budget) -> Result<Vec<u8>, Error> {
        let unpack = if self.flags & HAS_STRINGS != 0 { pack::strings } else { pack::runs };
        unpack(self.packed, self.len, budget)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blocks_one_after_the_other() {
        let block = |next: u32, number: u8, data: &[u8]| {
            [MARK, &next.to_le_bytes(), &[3, 1, 9, 0, 0, 0x80, number, 0, 2, 0, 0, 0], data].concat()
        };
        let start = [START, &[8, 0], &[0; 0x60]].concat();
        let at = start.len() as u32;
        let data =
            [start.clone(), block(at + 22, 1, b"ab"), block(at + 7, 2, b"cd"), block(0, 3, b"e")].concat();
        let file = File::parse(&data).unwrap();
        let all: Vec<_> = file.blocks().map(|block| (block.number, block.packed, block.is_cut_off)).collect();
        assert_eq!(all, [(1, &b"ab"[..], false), (2, b"cd", true), (3, b"e", false)]);
        assert_eq!(file.blocks().next().unwrap().place, at as usize);
        assert_eq!(file.blocks().next().unwrap().owner, 9);
        assert_eq!(File::parse(&start).unwrap().blocks().count(), 0);
        assert_eq!(File::parse(b"FFFFIIII\x09\0").unwrap_err(), Error::UnsupportedVersion);
        assert_eq!(File::parse(b"FFFFIII").unwrap_err(), Error::NotThisFormat);
    }

    #[test]
    fn the_head() {
        let mut data = vec![0; 0x90];
        data[..10].copy_from_slice(b"FFFFIIII\x08\0");
        data[MAIN] = 5;
        data[AUTHOR..AUTHOR + 6].copy_from_slice(b"Ann \0x");
        data[0x3a..0x42].copy_from_slice(&[0xc7, 7, 11, 26, 2, 22, 5, 11]);
        let file = File::parse(&data).unwrap();
        let head = file.head();
        assert_eq!((head.version, head.main, head.author, head.editor), (8, 5, &b"Ann"[..], &b""[..]));
        assert_eq!(head.made, Moment { year: 1991, month: 11, day: 26, hour: 22, minute: 5 });
    }
}
