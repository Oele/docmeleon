//! The blocks of a file, and the numbers in them.

use std::borrow::Cow;

use docmeleon_core::Error;

/// Where the parts of the head are: a sign, the version of the program, and how much of the file the blocks take.
const SIGN: usize = 6;
const VERSION: usize = 12;
const SIZE: usize = 18;
/// Where the first block begins, and in steps of how many bytes blocks are.
const FIRST: usize = 0x30;
const STEP: usize = 16;
/// How long the shortest head of a block is.
const HEAD: usize = 10;
/// Framework III and what came after it: their versions are higher, and their blocks say where their content begins.
const LATER: u16 = 0xc0;

/// A file of Framework.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct File<'a> {
    data: Cow<'a, [u8]>,
}

/// A block of a file: a frame, a row, a cell, a name, a program, or something that belongs to one of these.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Block<'a> {
    /// Where it begins in the file.
    pub place: usize,
    /// The number by which other blocks name it. It is even.
    pub number: u16,
    /// Bits of which little is known.
    pub bits: u8,
    /// What it is.
    pub kind: u8,
    /// How long its content is: letters, or numbers of two bytes.
    pub len: u16,
    /// All its bytes, as far as they are there.
    pub data: &'a [u8],
    /// Whether they all are.
    pub is_whole: bool,
}

/// Whether the bytes are those of a file of Framework.
pub fn is_framework(data: &[u8]) -> bool {
    data.starts_with(b"\x03\0")
        && data.get(SIGN - 1) == Some(&0)
        && data.get(SIGN..VERSION) == Some(b"\xed\xfb\0\0\0\0")
        && data.len() > FIRST + HEAD
}

impl<'a> File<'a> {
    /// Takes the bytes of a file.
    pub fn parse(data: &'a [u8]) -> Result<File<'a>, Error> {
        if !is_framework(data) {
            return Err(Error::NotThisFormat);
        }
        Ok(File { data: data.into() })
    }

    /// The bytes that [`File::parse`] took.
    pub fn to_bytes(&self) -> &[u8] {
        &self.data
    }

    /// The same, with bytes of its own.
    pub fn into_owned(self) -> File<'static> {
        File { data: self.data.into_owned().into() }
    }

    /// The version of the program that saved it: 110 to 141 are Framework II, 228 to 255 Framework III, 318 to 354 Framework IV.
    pub fn version(&self) -> u16 {
        word(&self.data, VERSION)
    }

    /// Whether it is by Framework II.
    pub(crate) fn is_early(&self) -> bool {
        self.version() < LATER
    }

    /// The blocks, one after the other. The first is the frame that all others are in.
    pub fn blocks(&self) -> impl Iterator<Item = Block<'_>> {
        let end = FIRST + usize::from(word(&self.data, SIZE)) * STEP;
        let data = &self.data[..end.min(self.data.len())];
        let mut place = FIRST;
        std::iter::from_fn(move || {
            let rest = data.get(place..).filter(|rest| rest.len() >= HEAD)?;
            let size = usize::from(word(rest, 0)) * STEP;
            if size == 0 {
                return None;
            }
            let block = Block {
                place,
                number: word(rest, 2),
                bits: rest[4],
                kind: rest[5],
                len: word(rest, 6),
                data: &rest[..size.min(rest.len())],
                is_whole: size <= rest.len(),
            };
            place += size;
            Some(block)
        })
    }
}

/// The number in two bytes, or 0 where there are none.
pub(crate) fn word(data: &[u8], at: usize) -> u16 {
    match data.get(at..at.saturating_add(2)) {
        Some(&[low, high]) => u16::from_le_bytes([low, high]),
        _ => 0,
    }
}
