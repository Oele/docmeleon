//! The parts of an older file. It is made as a disk: a list of parts, blocks, and a table that says which block follows which.

use docmeleon_core::{Budget, Error};

use crate::bytes::{from, long, word};
use crate::file::Version;

/// Where the table of blocks starts.
const TABLE: usize = 0x100;
/// How many numbers a piece of the table has before those of its blocks: the first block that it is about, the last one, the block
/// with the next piece, and five more.
const HEAD: usize = 8;
/// How many parts a file can have.
const ENTRIES: usize = 8;
/// How long an entry in the list of parts is.
const ENTRY: usize = 64;
/// The size of a piece of the table that has a block, or more, for itself.
const PIECE: usize = 1024;

/// What the parts are for.
pub(crate) const SETTINGS: u16 = 0;
pub(crate) const TEXT: u16 = 2;
pub(crate) const LOOKS: u16 = 3;
pub(crate) const RUNS: u16 = 0x0f;
pub(crate) const FRAMES: u16 = 0x10;
pub(crate) const DRAWING: u16 = 0x17;
pub(crate) const MACROS: u16 = 0x1d;

/// How the content of versions 3 and 4 is made unreadable starts from what the first word becomes, and goes on with a number that
/// follows from it.
const TEXT_KEY: u16 = 0x45c3;
const SETTINGS_KEY: u16 = 0x89f6;

#[derive(Debug)]
pub(crate) struct Parts {
    parts: Vec<(u16, Vec<u8>)>,
    /// All blocks are there.
    pub(crate) is_whole: bool,
}

/// How a version is laid out.
struct Layout {
    /// Where the list of parts is.
    list: usize,
    /// Where block 0 is.
    blocks: usize,
    /// How long a block is.
    block: usize,
    /// How long the first piece of the table is.
    first: usize,
    /// Numbers of blocks have four bytes.
    is_long: bool,
}

impl Parts {
    pub(crate) fn new(data: &[u8], version: Version, budget: &mut Budget) -> Result<Parts, Error> {
        let layout = match version {
            Version::Four => Layout { list: 0x400, blocks: 0x400, block: 1024, first: 0x300, is_long: false },
            _ => Layout {
                list: 0x600,
                blocks: 0x600,
                block: 512,
                first: 0x100,
                is_long: version == Version::Six,
            },
        };
        let next = table(data, &layout, budget)?;
        let mut all = Parts { parts: Vec::new(), is_whole: true };
        for entry in 0..ENTRIES {
            let entry = from(data, layout.list + ENTRY * entry, ENTRY);
            if !matches!(word(entry, 0), 1 | 2) {
                continue;
            }
            let (first, size) = match layout.is_long {
                true => (long(entry, 8), long(entry, 16)),
                false => (u32::from(word(entry, 8)), long(entry, 12)),
            };
            let mut part = chain(data, &layout, &next, first, size as usize, budget)?;
            all.is_whole &= part.len() == size as usize;
            let number = word(entry, 2);
            // In the newer ones the size stands in the part once more.
            if version != Version::Four {
                part.drain(..part.len().min(4));
            }
            all.parts.push((number, part));
        }
        if version == Version::Four {
            all.uncover();
        }
        Ok(all)
    }

    pub(crate) fn get(&self, number: u16) -> &[u8] {
        self.parts.iter().find(|(own, _)| *own == number).map_or(&[], |(_, data)| data)
    }

    /// Makes the parts of versions 3 and 4 readable. Their first words are 0 as they were, so that what stands there is where the
    /// numbers start with which the words were changed; but the text has none and goes with the looks.
    fn uncover(&mut self) {
        let start = |number| word(self.get(number), 0);
        let (settings, text) = (start(SETTINGS), start(LOOKS));
        for (number, data) in &mut self.parts {
            match *number {
                SETTINGS => uncover(data, settings, SETTINGS_KEY),
                TEXT | LOOKS => uncover(data, text, TEXT_KEY),
                _ => {}
            }
        }
    }
}

/// Changes the words of each block back.
fn uncover(data: &mut [u8], start: u16, key: u16) {
    let turn = start ^ key;
    for block in data.chunks_mut(1024) {
        let mut own = start;
        for pair in block.chunks_mut(2) {
            for (byte, with) in pair.iter_mut().zip(own.to_le_bytes()) {
                *byte ^= with;
            }
            own = own << 1 ^ if own & 0x8000 != 0 { turn } else { 0 };
        }
    }
}

/// Which block follows each, and `u32::MAX` where none does.
fn table(data: &[u8], layout: &Layout, budget: &mut Budget) -> Result<Vec<u32>, Error> {
    let size = if layout.is_long { 4 } else { 2 };
    let number = |at: usize| match layout.is_long {
        true => long(data, at),
        false => Some(word(data, at)).filter(|&own| own != u16::MAX).map_or(u32::MAX, u32::from),
    };
    let blocks = data.len().saturating_sub(layout.blocks) / layout.block + 1;
    budget.memory(4 * blocks)?;
    let mut next = vec![u32::MAX; blocks];
    let (mut at, mut room) = (TABLE, layout.first);
    // No more pieces than there are blocks.
    for _ in 0..blocks {
        budget.work(room)?;
        let first = number(at) as usize;
        for (block, place) in (first..blocks).zip(HEAD..room / size) {
            next[block] = number(at + size * place);
        }
        let piece = number(at + 2 * size);
        if piece == u32::MAX || piece == 0 || piece as usize >= blocks {
            break;
        }
        (at, room) = (layout.blocks + layout.block * piece as usize, PIECE);
    }
    Ok(next)
}

/// What stands in a chain of blocks.
fn chain(
    data: &[u8],
    layout: &Layout,
    next: &[u32],
    first: u32,
    size: usize,
    budget: &mut Budget,
) -> Result<Vec<u8>, Error> {
    let mut all = Vec::new();
    let mut block = first;
    while all.len() < size.min(data.len()) {
        let Some(&after) = next.get(block as usize) else { break };
        let own = from(data, layout.blocks + layout.block * block as usize, layout.block);
        if own.is_empty() {
            break;
        }
        budget.memory(own.len())?;
        all.extend_from_slice(own);
        block = after;
    }
    all.truncate(size);
    Ok(all)
}
