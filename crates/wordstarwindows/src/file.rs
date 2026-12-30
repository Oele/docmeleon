//! The groups of a file, and what is in them.

use std::borrow::Cow;

use docmeleon_core::{Budget, Error};

/// What a file begins with.
const START: &[u8] = b"# VV # ";
/// Where the list of groups begins, and how long an entry of it is.
const LIST: usize = 0x248;
const GROUP: usize = 72;
/// How long an entry of the list of items in a group is, and what each item has before its data.
const ITEM: usize = 16;
const HEAD: usize = 8;
/// The place of an item that is not there.
const NOWHERE: u32 = u32::MAX;

/// A file of WordStar for Windows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct File<'a> {
    data: Cow<'a, [u8]>,
}

/// One of the groups of a file.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Group<'a> {
    /// Its number, by which others name it: from 1 on.
    pub number: u16,
    /// Its name, without the point and what comes after it: `WORK1001`.
    pub name: &'a [u8],
    /// What it is.
    pub kind: u16,
    /// Where it begins in the file; 0 if it has nothing.
    pub place: usize,
    /// How many items it has. If none, it has only data.
    pub count: u16,
    /// How long its text is, if it has text.
    pub text_len: usize,
    /// How long its data is, if that is not in items.
    pub data_len: usize,
    /// Of the text of a table: which item of the group `BUFMAN` says where its cells are.
    pub cells: u16,
    /// The file from where the group begins.
    rest: &'a [u8],
}

/// An item of a group.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Item<'a> {
    /// What the list says of it beside its place and its length.
    pub about: [u8; 8],
    /// Its bytes, without the numbers of the item itself that stand before them.
    pub data: &'a [u8],
    /// Whether they all are there.
    pub is_whole: bool,
}

/// Whether the bytes are those of a file of WordStar for Windows.
pub fn is_wordstar_windows(data: &[u8]) -> bool {
    data.starts_with(START)
}

impl<'a> File<'a> {
    /// Takes the bytes of a file.
    pub fn parse(data: &'a [u8]) -> Result<File<'a>, Error> {
        if is_wordstar_windows(data) { Ok(File { data: data.into() }) } else { Err(Error::NotThisFormat) }
    }

    /// The bytes of the file.
    pub fn to_bytes(&self) -> &[u8] {
        &self.data
    }

    /// The same without the bytes that it was read from.
    pub fn into_owned(self) -> File<'static> {
        File { data: self.data.into_owned().into() }
    }

    /// The groups, in the order of the file. Entries that are not used are left out.
    pub fn groups(&self) -> impl Iterator<Item = Group<'_>> {
        // The list has no length: it ends where the first group begins.
        let mut end = self.data.len();
        let entries = self.data.get(LIST..).unwrap_or_default().as_chunks::<GROUP>().0;
        let numbered = entries.iter().zip(1..=u16::MAX).map_while(move |(entry, number)| {
            if LIST + usize::from(number) * GROUP > end {
                return None;
            }
            let place = long(entry, 26) as usize;
            if entry[0] != 0 && place != 0 {
                end = end.min(place);
            }
            Some((entry, number, place))
        });
        numbered.filter(|(entry, ..)| entry[0] != 0).map(|(entry, number, place)| {
            let name = entry[..12].split(|&byte| byte == 0 || byte == b'.').next().unwrap_or_default();
            Group {
                number,
                name,
                kind: word(entry, 14),
                place,
                count: if place == 0 { 0 } else { word(entry, 40) },
                text_len: long(entry, 30) as usize,
                data_len: long(entry, 34) as usize,
                cells: word(entry, 42),
                rest: if place == 0 { &[] } else { self.data.get(place..).unwrap_or_default() },
            }
        })
    }
}

impl<'a> Group<'a> {
    fn entry(&self, number: u16) -> Option<&'a [u8; ITEM]> {
        self.rest.get(usize::from(number) * ITEM..)?.first_chunk()
    }

    /// The item with this number, counted from 0, if there is one.
    pub fn item(&self, number: u16) -> Option<Item<'a>> {
        if number >= self.count {
            return None;
        }
        let entry = self.entry(number)?;
        let (from, len) = (long(entry, 2), usize::from(word(entry, 6)));
        if from == NOWHERE || len < HEAD {
            return None;
        }
        let rest = self.rest.get(usize::from(self.count) * ITEM..)?.get(from as usize..).unwrap_or_default();
        let data = &rest[..len.min(rest.len())];
        let about = entry.last_chunk().copied().unwrap_or_default();
        Some(Item { about, data: data.get(HEAD..).unwrap_or_default(), is_whole: data.len() == len })
    }

    /// All of its items that are there, with their numbers.
    pub fn items(&self) -> impl Iterator<Item = (u16, Item<'a>)> {
        let this = *self;
        (0..self.count).filter_map(move |number| Some((number, this.item(number)?)))
    }

    /// The bytes of a group without items, as far as they are there.
    pub fn data(&self) -> &'a [u8] {
        if self.count == 0 { &self.rest[..self.data_len.min(self.rest.len())] } else { &[] }
    }

    /// Its text with the codes in it, which is in blocks that name each other, and whether all of it is there.
    pub(crate) fn text(&self, budget: &mut Budget) -> Result<(Vec<u8>, bool), Error> {
        let mut text = Vec::new();
        // The first item has no data, but its entry names the first block.
        let mut next = self.entry(0).filter(|_| self.count > 0).map_or(0, |first| word(first, 14));
        // Blocks in a circle end where there are no more than the group has.
        for _ in 0..self.count {
            let Some(block) = self.item(next).filter(|_| next != 0) else { break };
            let used = usize::from(word(&block.about, 2)).min(block.data.len());
            budget.work(used + 1)?;
            budget.memory(used)?;
            text.extend_from_slice(&block.data[..used]);
            next = word(&block.about, 6);
        }
        let is_whole = text.len() == self.text_len;
        Ok((text, is_whole))
    }
}

/// The number at a place, which is 0 behind the end.
pub(crate) fn word(data: &[u8], at: usize) -> u16 {
    data.get(at..).and_then(|rest| rest.first_chunk()).map_or(0, |two| u16::from_le_bytes(*two))
}

/// The same with four bytes.
pub(crate) fn long(data: &[u8], at: usize) -> u32 {
    data.get(at..).and_then(|rest| rest.first_chunk()).map_or(0, |four| u32::from_le_bytes(*four))
}

/// The byte at a place, which is 0 behind the end.
pub(crate) fn byte(data: &[u8], at: usize) -> u8 {
    data.get(at).copied().unwrap_or(0)
}

/// What is before the first byte that is 0.
pub(crate) fn until_nought(data: &[u8]) -> &[u8] {
    data.split(|&byte| byte == 0).next().unwrap_or_default()
}
