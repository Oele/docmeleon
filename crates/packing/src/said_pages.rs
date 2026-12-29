//! Pages of 128 bytes that say something of stretches of a text, as Windows Write, Word for DOS and the first Word for the Macintosh
//! have them.
//!
//! A page starts with where in the file its first stretch starts, has up to twenty entries with where a stretch ends and where on
//! the page it is said what holds for it, and ends with the number of its entries. The first page of a file is its head, and the text comes
//! after it.

use std::ops::Range;

use docmeleon_core::{Budget, Error};

/// How long a page is.
pub const PAGE: usize = 128;
/// On a page with looks: where the first entry is, how long each is, and where their number is.
const ENTRIES: usize = 4;
const ENTRY: usize = 6;
const COUNT: usize = PAGE - 1;
/// An entry that says nothing says this.
const NOTHING: u16 = 0xffff;

/// Which byte of a number is the first.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Order {
    /// The lowest, as on computers with DOS.
    #[default]
    Lowest,
    /// The highest, as on the Macintosh and the Atari ST.
    Highest,
}

impl Order {
    /// Two bytes as a number, if they are there.
    pub fn word(self, data: &[u8], at: usize) -> Option<u16> {
        let bytes = *data.get(at..)?.first_chunk()?;
        Some(if self == Order::Lowest { u16::from_le_bytes(bytes) } else { u16::from_be_bytes(bytes) })
    }

    /// Four bytes as a number, if they are there.
    pub fn long(self, data: &[u8], at: usize) -> Option<usize> {
        let bytes = *data.get(at..)?.first_chunk()?;
        let number =
            if self == Order::Lowest { u32::from_le_bytes(bytes) } else { u32::from_be_bytes(bytes) };
        Some(number as usize)
    }
}

/// Two bytes as a number, the lowest first, if they are there.
pub fn word(data: &[u8], at: usize) -> Option<u16> {
    Order::Lowest.word(data, at)
}

/// Four bytes as a number, the lowest first, if they are there.
pub fn long(data: &[u8], at: usize) -> Option<usize> {
    Order::Lowest.long(data, at)
}

/// Reads what these pages say: up to where in the text each stretch goes, and the bytes that hold for it. What is damaged is left out and
/// counted.
pub fn read<'a>(
    data: &'a [u8],
    pages: Range<usize>,
    order: Order,
    damaged: &mut u32,
    budget: &mut Budget,
) -> Result<Vec<(usize, &'a [u8])>, Error> {
    // Without any text a file says how nothing looks.
    let has_text = order.long(data, 14).is_some_and(|end| end > PAGE);
    let mut all = Vec::new();
    let mut last = 0;
    for page in pages {
        let Some(page) = data.get(page * PAGE..(page + 1) * PAGE) else {
            *damaged += 1;
            break;
        };
        budget.work(PAGE)?;
        let said = &page[ENTRIES..COUNT];
        for entry in said.as_chunks::<ENTRY>().0.iter().take(page[COUNT].into()) {
            let end = order.long(entry, 0).unwrap_or(0).saturating_sub(PAGE);
            let what = order.word(entry, 4).unwrap_or(NOTHING);
            if end <= last {
                *damaged += u32::from(end < last || has_text);
                continue;
            }
            let what = if what == NOTHING {
                &[][..]
            } else {
                let from = said.get(usize::from(what)..).unwrap_or_default();
                *damaged += u32::from(from.is_empty());
                let len = from.first().map_or(0, |&len| usize::from(len));
                &from[from.len().min(1)..from.len().min(1 + len)]
            };
            budget.memory(size_of::<(usize, &[u8])>() + 2 * what.len())?;
            all.push((end, what));
            last = end;
        }
    }
    Ok(all)
}

/// Goes on to the next page.
pub fn fill(data: &mut Vec<u8>) {
    data.resize(data.len().next_multiple_of(PAGE), 0);
}

/// Writes pages with what is said of stretches of the text. What several of them say is on a page once.
pub fn put(data: &mut Vec<u8>, all: impl Iterator<Item = (usize, Vec<u8>)>) {
    let mut start = PAGE as u32;
    let mut entries: Vec<(u32, usize)> = Vec::new();
    // What is said is at the end of the page, the last first.
    let mut said: Vec<(usize, Vec<u8>)> = Vec::new();
    let mut put = |start: &mut u32, entries: &mut Vec<(u32, usize)>, said: &mut Vec<(usize, Vec<u8>)>| {
        let mut page = [0; PAGE];
        page[..ENTRIES].copy_from_slice(&start.to_le_bytes());
        for (i, (end, at)) in entries.iter().enumerate() {
            let entry = &mut page[ENTRIES + i * ENTRY..][..ENTRY];
            entry[..4].copy_from_slice(&end.to_le_bytes());
            entry[4..].copy_from_slice(&((at - ENTRIES) as u16).to_le_bytes());
            *start = *end;
        }
        for (at, what) in said.iter() {
            page[*at] = what.len() as u8;
            page[at + 1..at + 1 + what.len()].copy_from_slice(what);
        }
        page[COUNT] = entries.len() as u8;
        data.extend(page);
        entries.clear();
        said.clear();
    };
    for (end, what) in all {
        let end = (end + PAGE) as u32;
        let known = said.iter().find(|(_, other)| *other == what).map(|(at, _)| *at);
        let lowest = said.last().map_or(COUNT, |(at, _)| *at);
        let room = lowest - (ENTRIES + (entries.len() + 1) * ENTRY).min(lowest);
        let (at, is_new) = match known {
            Some(at) if lowest >= ENTRIES + (entries.len() + 1) * ENTRY => (at, false),
            None if room > what.len() => (lowest - what.len() - 1, true),
            _ => {
                put(&mut start, &mut entries, &mut said);
                (COUNT - what.len() - 1, true)
            }
        };
        if is_new {
            said.push((at, what));
        }
        entries.push((end, at));
    }
    put(&mut start, &mut entries, &mut said);
}

/// The bytes up to the last one that is not as usual, and at least one: a reader takes the others as usual.
pub fn shorten(mut said: Vec<u8>, usual: &[u8]) -> Vec<u8> {
    while said.len() > 1 && said.last() == usual.get(said.len() - 1) {
        said.pop();
    }
    said
}

/// What is said, with the usual after it.
pub fn lengthen<const N: usize>(said: &[u8], mut usual: [u8; N]) -> [u8; N] {
    let len = said.len().min(N);
    usual[..len].copy_from_slice(&said[..len]);
    usual
}
