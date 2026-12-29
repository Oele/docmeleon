//! The styles of a file: a stream that StarOffice's programs have in common, in the form of StarOffice 3 and in a newer one.
//!
//! What a style says is stored once for all styles that say it, in a list that the styles point into.

use std::collections::HashMap;

use docmeleon_core::{Budget, Error};

use crate::bytes::{Bytes, long_at, word_at};
use crate::letters;

/// Something that is said of characters, paragraphs, frames or pages.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Attribute<'a> {
    /// What it is about, by the number that the text has for it.
    pub(crate) id: u16,
    /// In which form it is stored.
    pub(crate) version: u16,
    pub(crate) data: &'a [u8],
}

/// A style as the file has it.
#[derive(Clone, Debug)]
pub(crate) struct Stored<'a> {
    pub(crate) name: String,
    pub(crate) parent: String,
    pub(crate) next: String,
    pub(crate) family: u16,
    pub(crate) attributes: Vec<Attribute<'a>>,
    /// The level of a heading, counted from 0.
    pub(crate) level: Option<u8>,
}

impl Stored<'_> {
    /// The families that this library knows.
    pub(crate) const CHARACTER: u16 = 1;
    pub(crate) const PARAGRAPH: u16 = 2;
}

/// All that is in the stream.
#[derive(Clone, Debug, Default)]
pub(crate) struct Pool<'a> {
    /// What holds where no style says anything.
    pub(crate) defaults: Vec<Attribute<'a>>,
    pub(crate) styles: Vec<Stored<'a>>,
    /// Something in it does not fit.
    pub(crate) is_broken: bool,
}

/// What is stored once: by its kind, in which form it is, and the data by their numbers.
type Items<'a> = HashMap<u16, (u16, HashMap<u16, &'a [u8]>)>;

/// How many bytes the head of an item of the newer form has.
const ITEM_HEAD: usize = 8;

/// What the kinds of a pool are called in the text: the first kind of those that say something of paragraphs, and of those of frames.
#[derive(Clone, Copy)]
struct Kinds {
    paragraphs: u16,
    frames: u16,
}

impl Kinds {
    fn of(version: u16) -> Kinds {
        match version {
            0 => Kinds { paragraphs: 0x1c, frames: 0x24 },
            1 | 2 => Kinds { paragraphs: 0x23, frames: 0x2e },
            _ => Kinds { paragraphs: 0x37, frames: 0x4c },
        }
    }

    /// The number that the text has for a kind.
    fn id(self, kind: u16) -> u16 {
        match kind {
            0 => 0,
            _ if kind < self.paragraphs => 0x1000 + kind - 1,
            _ if kind < self.frames => 0x4000 + kind - self.paragraphs,
            _ => 0x5000 + (kind - self.frames).min(0xfff),
        }
    }
}

/// Reads the stream.
pub(crate) fn pool<'a>(data: &'a [u8], budget: &mut Budget) -> Result<Pool<'a>, Error> {
    budget.work(data.len())?;
    let is_old = data.get(2) == Some(&1);
    let mut pool = Pool::default();
    let read = if is_old { old(data, &mut pool, budget)? } else { new(data, &mut pool, budget)? };
    pool.is_broken = read.is_none();
    Ok(pool)
}

/// The parts of a record of the newer form that has a table of where they start. The table stands behind them.
fn parts<'a>(data: &'a [u8], at: usize, budget: &mut Budget) -> Result<Vec<&'a [u8]>, Error> {
    let mut parts = Vec::new();
    let head = at.checked_add(8).and_then(|at| word_at(data, at)).zip(long_at(data, at.saturating_add(10)));
    let Some((count, table)) = head else { return Ok(parts) };
    let table = table as usize;
    let start = |n: usize| {
        if n == usize::from(count) {
            return Some(table);
        }
        let entry = long_at(data, table.checked_add(4 * n)?)?;
        at.checked_add(entry as usize >> 8)
    };
    let entries = data.len().saturating_sub(table) / 4;
    budget.memory(entries.min(count.into()) * size_of::<&[u8]>())?;
    let mut from = start(0);
    for n in 1..=usize::from(count) {
        // Parts that do not come after each other are none.
        let to = start(n);
        let Some(part) = from.zip(to).and_then(|(from, to)| data.get(from..to)) else { break };
        parts.push(part);
        from = to;
    }
    Ok(parts)
}

/// The newer form. None if something in it does not fit.
fn new<'a>(data: &'a [u8], pool: &mut Pool<'a>, budget: &mut Budget) -> Result<Option<()>, Error> {
    const HEAD: usize = 10;
    /// What the records of the list are.
    const ITEMS: u16 = 0x30;
    const DEFAULTS: u16 = 0x50;
    let size = |at: usize| long_at(data, at).map(|head| (head >> 8) as usize);
    let Some(end) = size(HEAD).and_then(|size| size.checked_add(HEAD + 4)) else { return Ok(None) };
    // Its first record has the version and a name.
    let Some(version) = word_at(data, HEAD + 8) else { return Ok(None) };
    let kinds = Kinds::of(version);
    let Some(first) = size(HEAD + 4) else { return Ok(None) };
    let mut items = Items::new();
    let mut at = HEAD + 8 + first;
    while at < end {
        let Some(len) = size(at) else { return Ok(None) };
        match word_at(data, at + 6) {
            Some(ITEMS) => {
                for part in parts(data, at, budget)? {
                    let [Some(kind), Some(version)] = [2, 4].map(|at| word_at(part, at)) else { continue };
                    // It says itself where the table with its data is, from the start of the stream.
                    let from = part.as_ptr() as usize - data.as_ptr() as usize + ITEM_HEAD;
                    let mut own = HashMap::new();
                    for item in parts(data, from, budget)? {
                        if let (Some(number), Some(item)) = (word_at(item, 0), item.get(4..)) {
                            budget.memory(48)?;
                            own.insert(number, item);
                        }
                    }
                    items.insert(kind, (version, own));
                }
            }
            Some(DEFAULTS) => {
                for part in parts(data, at, budget)? {
                    let [Some(kind), Some(version)] = [2, 4].map(|at| word_at(part, at)) else { continue };
                    let Some(data) = part.get(6..) else { continue };
                    pool.defaults.push(Attribute { id: kinds.id(kind), version, data });
                }
            }
            _ => {}
        }
        at = at.saturating_add(len + 4);
    }
    // After the pool comes a record with two in it: the set of characters, and the styles.
    let Some(head) = size(end + 4) else { return Ok(None) };
    let Some(set) = word_at(data, end + 12) else { return Ok(None) };
    for part in parts(data, end + 8 + head, budget)? {
        let mut bytes = Bytes(part);
        let Some(style) = style(&mut bytes, set as u8, 4, &items, kinds, budget)? else { return Ok(None) };
        pool.styles.push(style);
    }
    Ok(Some(()))
}

/// The form of StarOffice 3. None if something in it does not fit.
fn old<'a>(data: &'a [u8], pool: &mut Pool<'a>, budget: &mut Budget) -> Result<Option<()>, Error> {
    const LENGTHS: &[u8] = &[0x33, 0x33];
    const END: &[u8] = &[0xee; 4];
    let kinds = Kinds::of(0);
    let mut bytes = Bytes(data);
    let mut lengths = Bytes(&[]);
    let mut head = || {
        bytes.take(6)?;
        bytes.words()?;
        let size = bytes.long()? as usize;
        // How long everything in the list is stands behind it.
        // The first files count two less.
        let mut behind = Bytes(
            [size, size.wrapping_sub(2)]
                .into_iter()
                .find_map(|from| bytes.0.get(from..)?.strip_prefix(LENGTHS))?,
        );
        let count = behind.long()? as usize;
        lengths = Bytes(behind.take(count)?);
        behind.take(4).filter(|mark| *mark == END)?;
        bytes.take(2)?;
        Some(behind)
    };
    let Some(mut behind) = head() else { return Ok(None) };
    let mut items = Items::new();
    while let Some(kind) = bytes.word().filter(|&kind| kind != 0) {
        let [Some(_), Some(version), Some(count)] = [(); 3].map(|()| bytes.word()) else { return Ok(None) };
        let mut own = HashMap::new();
        for number in 0..count {
            let Some(item) = lengths.long().and_then(|n| bytes.take(n as usize)) else { return Ok(None) };
            budget.memory(48)?;
            own.insert(number, item.get(2..).unwrap_or_default());
        }
        items.insert(kind, (version, own));
    }
    bytes.take(2);
    while let Some(kind) = bytes.word().filter(|&kind| kind != 0) {
        let [Some(_), Some(version)] = [(); 2].map(|()| bytes.word()) else { return Ok(None) };
        let size = lengths.long().map_or(0, |n| (n as usize).saturating_sub(6));
        let Some(data) = bytes.take(size) else { return Ok(None) };
        pool.defaults.push(Attribute { id: kinds.id(kind), version, data });
    }
    // The first files have no version here, and less behind the name of a style.
    let has_version = word_at(behind.0, 0) == Some(0x32);
    if has_version {
        behind.take(2);
    }
    let (Some(set), Some(count)) = (behind.word(), behind.word()) else { return Ok(None) };
    let help = if has_version { 4 } else { 2 };
    for _ in 0..count {
        let Some(style) = style(&mut behind, set as u8, help, &items, kinds, budget)? else {
            return Ok(None);
        };
        pool.styles.push(style);
    }
    Ok(Some(()))
}

/// A style, which is the same in both forms. `help` is how many bytes the number of its help has.
fn style<'a>(
    bytes: &mut Bytes<'a>,
    set: u8,
    help: usize,
    items: &Items<'a>,
    kinds: Kinds,
    budget: &mut Budget,
) -> Result<Option<Stored<'a>>, Error> {
    /// What stands instead of a number for something that is stored here.
    const HERE: u16 = 0xffff;
    /// The level of what is no heading.
    const NO_LEVEL: u8 = 9;
    let mut head = || {
        let names = [bytes.words()?, bytes.words()?, bytes.words()?];
        let family = bytes.word()?;
        bytes.take(2)?;
        bytes.words()?;
        bytes.take(help)?;
        Some((names, family, bytes.word()?))
    };
    let Some((names, family, count)) = head() else { return Ok(None) };
    budget.memory(size_of::<Stored<'_>>() + 3 * names.iter().map(|name| name.len()).sum::<usize>())?;
    let mut attributes = Vec::new();
    for _ in 0..count {
        let [Some(kind), Some(_), Some(number)] = [(); 3].map(|()| bytes.word()) else { return Ok(None) };
        let id = kinds.id(kind);
        budget.memory(size_of::<Attribute<'_>>())?;
        if number == HERE {
            let own = bytes
                .word()
                .zip(bytes.long())
                .and_then(|(version, n)| Some((version, bytes.take(n as usize)?)));
            let Some((version, data)) = own else { return Ok(None) };
            attributes.push(Attribute { id, version, data });
        } else if let Some((version, data)) =
            items.get(&kind).and_then(|(version, own)| Some((version, own.get(&number)?)))
        {
            attributes.push(Attribute { id, version: *version, data });
        }
    }
    let behind = bytes.word().and_then(|_| bytes.long()).and_then(|n| bytes.take(n as usize));
    let Some(behind) = behind else { return Ok(None) };
    let [name, parent, next] = names.map(|name| letters::text(set, name));
    let level = behind.get(2).copied().filter(|&level| level <= NO_LEVEL);
    Ok(Some(Stored { name, parent, next, family, attributes, level }))
}
