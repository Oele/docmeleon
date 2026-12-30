//! The tables of a file.

use std::borrow::Cow;

use docmeleon_core::Error;

use crate::bytes::{long, word};

/// What a file begins with, and what stands behind its numbers.
const START: &[u8] = &[b'M', b'V', 0, 0xff, 0x0c, 0, 0x0e, 0];
const NAME: &[u8] = b"-YA1";
const NAME_PLACE: usize = 12;
/// Where the number of the version is, how many tables there are, and where their list begins.
const VERSION: usize = 8;
const COUNT: usize = 20;
const LIST: usize = 22;
/// How long an entry of the list is.
const ENTRY: usize = 8;

/// The tables that are read, by their numbers.
pub(crate) mod id {
    pub(crate) const FONTS: u16 = 0x00;
    pub(crate) const LOOKS: u16 = 0x01;
    pub(crate) const PARAGRAPHS: u16 = 0x02;
    pub(crate) const LETTER_STYLES: u16 = 0x03;
    pub(crate) const TEXT: u16 = 0x04;
    pub(crate) const STYLES: u16 = 0x05;
    pub(crate) const TABS: u16 = 0x06;
    pub(crate) const LISTS: u16 = 0x07;
    pub(crate) const BORDERS: u16 = 0x08;
    pub(crate) const PAPER: u16 = 0x0a;
    pub(crate) const PAGES: u16 = 0x0b;
    pub(crate) const SECTIONS: u16 = 0x0c;
    pub(crate) const INFO: u16 = 0x17;
    pub(crate) const CELLS: u16 = 0x19;
    pub(crate) const COLORS: u16 = 0x1f;
    pub(crate) const DRAWINGS: u16 = 0x2a;
}

/// What a file is laid out as, by the number that it has for that, in the order of time. The years are about those of the files that
/// were seen.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Version {
    /// 0: 1994 to 1996.
    First,
    /// 81: 1997.
    Second,
    /// 3: 1998 to 2000.
    Third,
    /// 8: 1999 to 2003.
    Fourth,
    /// 19: 2005 and 2006, the first with letters of two bytes.
    Fifth,
    /// 21: 2007 and 2008.
    Sixth,
    /// 23: 2009 and 2010.
    Seventh,
}

impl Version {
    fn of(number: u16) -> Option<Version> {
        Some(match number {
            0 => Version::First,
            81 => Version::Second,
            3 => Version::Third,
            8 => Version::Fourth,
            19 => Version::Fifth,
            21 => Version::Sixth,
            23 => Version::Seventh,
            _ => return None,
        })
    }

    /// Whether letters have two bytes, and with them much else.
    pub(crate) fn is_wide(self) -> bool {
        self >= Version::Fifth
    }
}

/// A file of the word processor.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct File<'a> {
    data: Cow<'a, [u8]>,
    version: Version,
    list: Vec<Entry>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Entry {
    id: u16,
    count: u16,
    start: usize,
    end: usize,
}

/// One of the tables of a file.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Table<'a> {
    /// What it is, as a number.
    pub id: u16,
    /// How many things are in it. Where there are more than 65,535, these are left out.
    pub count: u16,
    /// Where its bytes begin in the file.
    pub place: usize,
    /// Its bytes, up to the next table.
    pub data: &'a [u8],
}

/// Whether the bytes are those of a document of TextMaker.
pub fn is_textmaker(data: &[u8]) -> bool {
    data.starts_with(START) && data.get(NAME_PLACE..).is_some_and(|rest| rest.starts_with(NAME))
}

impl<'a> File<'a> {
    /// Takes the bytes of a file.
    pub fn parse(data: &'a [u8]) -> Result<File<'a>, Error> {
        if !is_textmaker(data) {
            return Err(Error::NotThisFormat);
        }
        let version = Version::of(word(data, VERSION)).ok_or(Error::UnsupportedVersion)?;
        let list = data.get(LIST..).unwrap_or_default().as_chunks::<ENTRY>().0;
        let list = &list[..list.len().min(word(data, COUNT).into())];
        let start = |entry: &[u8]| usize::try_from(long(entry, 4)).unwrap_or(usize::MAX).min(data.len());
        let mut starts: Vec<usize> = list.iter().map(|entry| start(entry)).collect();
        starts.sort_unstable();
        let entries = list.iter().map(|entry| {
            let start = start(entry);
            let next = starts.partition_point(|&other| other <= start);
            let end = starts.get(next).copied().unwrap_or(data.len());
            Entry { id: word(entry, 0), count: word(entry, 2), start, end }
        });
        Ok(File { data: data.into(), version, list: entries.collect() })
    }

    /// The bytes of the file.
    pub fn to_bytes(&self) -> &[u8] {
        &self.data
    }

    /// The same without the bytes that it was read from.
    pub fn into_owned(self) -> File<'static> {
        File { data: self.data.into_owned().into(), version: self.version, list: self.list }
    }

    /// How it is laid out.
    pub fn version(&self) -> Version {
        self.version
    }

    /// Its tables, in the order of its list.
    pub fn tables(&self) -> impl Iterator<Item = Table<'_>> {
        self.list.iter().map(|entry| Table {
            id: entry.id,
            count: entry.count,
            place: entry.start,
            data: &self.data[entry.start..entry.end],
        })
    }

    /// The table with this number; an empty one if there is none.
    pub fn table(&self, id: u16) -> Table<'_> {
        self.tables().find(|table| table.id == id).unwrap_or(Table { id, ..Table::default() })
    }
}
