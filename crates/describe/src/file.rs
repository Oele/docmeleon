//! The parts of a file, and the numbers in them.

use std::borrow::Cow;

use docmeleon_core::Error;

/// What a file begins with.
const START: &[u8] = b"\0\0\x04\0DeScribe  Copyright";
/// Where the list of parts begins.
const LIST: usize = 0x4a;
/// How long an entry of a list is, and the number of what ends one.
const ENTRY: usize = 16;
const END: u16 = 1;
/// More parts than this a list does not have: it is one per frame, and a few more.
const MOST: usize = 20_000;

/// A file of DeScribe.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct File<'a> {
    data: Cow<'a, [u8]>,
}

/// One of the parts of a file, or of a frame in it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Part<'a> {
    /// What it is.
    pub kind: u16,
    /// Where it begins in the file.
    pub place: usize,
    /// How long each of the things in it is, or 0.
    pub each: usize,
    /// Its bytes, as far as they are there.
    pub data: &'a [u8],
    /// Whether they all are.
    pub is_whole: bool,
}

/// Whether the bytes are those of a file of DeScribe.
pub fn is_describe(data: &[u8]) -> bool {
    data.starts_with(START)
}

impl<'a> File<'a> {
    /// Takes the bytes of a file.
    pub fn parse(data: &'a [u8]) -> Result<File<'a>, Error> {
        if is_describe(data) { Ok(File { data: data.into() }) } else { Err(Error::NotThisFormat) }
    }

    /// The bytes of the file.
    pub fn to_bytes(&self) -> &[u8] {
        &self.data
    }

    /// The same without the bytes that it was read from.
    pub fn into_owned(self) -> File<'static> {
        File { data: self.data.into_owned().into() }
    }

    /// The parts, in the order of the file.
    pub fn parts(&self) -> impl Iterator<Item = Part<'_>> {
        self.list(LIST, self.data.len())
    }

    /// The parts of a frame, which has a list of its own behind its number.
    pub fn parts_of(&self, frame: &Part<'_>) -> impl Iterator<Item = Part<'_>> {
        self.list(frame.place.saturating_add(4), frame.place.saturating_add(frame.data.len()))
    }

    fn list(&self, from: usize, to: usize) -> impl Iterator<Item = Part<'_>> {
        let list = self.data.get(from..to).unwrap_or_default();
        let entries =
            list.as_chunks::<ENTRY>().0.iter().take_while(|entry| word(*entry, 0) != END).take(MOST);
        entries.map(|entry| {
            let [place, len, each] = [2, 6, 10].map(|at| long(entry, at) as usize);
            let from = place.min(self.data.len());
            let data = &self.data[from..from.saturating_add(len).min(self.data.len())];
            Part { kind: word(entry, 0), place, each, data, is_whole: data.len() == len }
        })
    }
}

/// The number at a place, which is 0 behind the end.
pub(crate) fn word(data: &[u8], at: usize) -> u16 {
    data.get(at..at + 2).map_or(0, |two| u16::from_le_bytes([two[0], two[1]]))
}

/// The same with four bytes.
pub(crate) fn long(data: &[u8], at: usize) -> u32 {
    data.get(at..at + 4).map_or(0, |four| u32::from_le_bytes([four[0], four[1], four[2], four[3]]))
}

/// A number that may be below nought.
pub(crate) fn signed(data: &[u8], at: usize) -> i32 {
    long(data, at) as i32
}
