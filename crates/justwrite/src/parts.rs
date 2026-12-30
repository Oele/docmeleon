//! The blocks of a file by what they are and whose they are.

use std::collections::BTreeMap;
use std::collections::btree_map::Entry;
use std::rc::Rc;

use docmeleon_core::{Error, How, What};

use crate::file::{Block, File, word};
use crate::read::Reader;

/// What a block is.
pub(crate) type Kind = (u8, u8);

/// What the file and the program say of themselves, which is nothing of the document.
const ABOUT: Kind = (1, 0);
pub(crate) const DOCUMENT: Kind = (1, 1);
pub(crate) const TABLE: Kind = (1, 9);
pub(crate) const PICTURE: Kind = (1, 10);
pub(crate) const FONTS: Kind = (2, 0);
pub(crate) const PAGES: Kind = (2, 1);
pub(crate) const OBJECTS: Kind = (3, 1);
pub(crate) const FORMATS: Kind = (5, 1);
pub(crate) const TEXT: Kind = (6, 1);
/// A block with nothing in it.
const NOTHING: Kind = (7, 1);
/// The last one of a file.
const END: Kind = (0, 0);
const KNOWN: [Kind; 11] =
    [ABOUT, DOCUMENT, TABLE, PICTURE, FONTS, PAGES, OBJECTS, FORMATS, TEXT, NOTHING, END];

/// Blocks other than pictures are shorter than this, and pictures than that.
const MOST: usize = 1 << 16;
const MOST_OF_PICTURE: usize = 1 << 26;

/// Which block: what it is, whose, and its number.
pub(crate) type Key = (Kind, u16, u16);

/// The blocks, and those that were unpacked already.
#[derive(Debug, Default)]
pub(crate) struct Parts<'a> {
    blocks: BTreeMap<Key, Block<'a>>,
    unpacked: BTreeMap<Key, Rc<[u8]>>,
}

/// A name for other blocks, as a record has it: what they are, and whose.
pub(crate) fn reference(data: &[u8], at: usize) -> (Kind, u16) {
    let [kind, sub] = word(data, at).to_le_bytes();
    ((kind, sub), word(data, at + 2))
}

impl<'a> Parts<'a> {
    /// The numbers of the blocks of one kind and owner, in their order.
    pub(crate) fn numbers(&self, kind: Kind, owner: u16) -> Vec<u16> {
        self.blocks.range((kind, owner, 0)..=(kind, owner, u16::MAX)).map(|(key, _)| key.2).collect()
    }

    /// Whose blocks of this kind there are, and where the first of each is.
    pub(crate) fn owners(&self, kind: Kind) -> Vec<(u16, usize)> {
        let mut all: Vec<(u16, usize)> = Vec::new();
        for (key, block) in self.blocks.range((kind, 0, 0)..=(kind, u16::MAX, u16::MAX)) {
            if all.last().is_none_or(|last| last.0 != key.1) {
                all.push((key.1, block.place));
            }
        }
        all
    }

    /// Where a block is.
    pub(crate) fn place(&self, key: Key) -> Option<usize> {
        self.blocks.get(&key).map(|block| block.place)
    }
}

impl<'a> Reader<'a> {
    /// Takes the blocks of a file.
    pub(crate) fn blocks(&mut self, file: &'a File<'_>) -> Result<(), Error> {
        for block in file.blocks() {
            self.budget.memory(size_of::<(Key, Block<'_>)>() * 2)?;
            self.place = block.place;
            if block.is_cut_off {
                self.lose(What::Damage, How::Dropped);
            }
            let key = (block.kind, block.owner, block.number);
            if !KNOWN.contains(&block.kind) {
                self.lose(What::Unknown, How::Dropped);
            } else if let Entry::Vacant(place) = self.parts.blocks.entry(key) {
                place.insert(block);
            } else {
                self.lose(What::Damage, How::Dropped);
            }
        }
        Ok(())
    }

    /// The data of a block, if it is there. What is missing at its end is told.
    pub(crate) fn data(&mut self, key: Key) -> Result<Option<Rc<[u8]>>, Error> {
        if let Some(data) = self.parts.unpacked.get(&key) {
            return Ok(Some(data.clone()));
        }
        let Some(block) = self.parts.blocks.get(&key).copied() else { return Ok(None) };
        let is_picture = key.0 == PICTURE;
        let most = if is_picture { MOST_OF_PICTURE } else { MOST };
        let data = if block.len > most { Vec::new() } else { block.unpack(&mut self.budget)? };
        if data.len() < block.len {
            self.lose_at(What::Damage, How::Dropped, block.place);
        }
        let data: Rc<[u8]> = data.into();
        if !is_picture {
            self.parts.unpacked.insert(key, data.clone());
        }
        Ok(Some(data))
    }
}
