//! What the blocks of a file are to each other.

use std::collections::HashMap;

use docmeleon_core::{Budget, Error};

use crate::file::{Block, File, word};
use crate::letters::{Ruler, ruler_before};

/// The kinds of blocks.
pub(crate) const TEXT: u8 = 0x00;
pub(crate) const GRAPH: u8 = 0x02;
/// Frames in a frame.
pub(crate) const FRAMES: u8 = 0x0a;
/// How the records of a database are shown one by one.
pub(crate) const FORMS: u8 = 0x0b;
pub(crate) const OUTLINE: u8 = 0x0c;
pub(crate) const ROW: u8 = 0x0d;
/// A spreadsheet or a database.
pub(crate) const SHEET: u8 = 0x0e;
pub(crate) const LIBRARY: u8 = 0x13;
const STRING: u8 = 0x04;
const OPTIONS: u8 = 0x06;
pub(crate) const TEXT_CELL: u8 = 0x07;
pub(crate) const NUMBER_CELL: u8 = 0x08;
const NAME: u8 = 0x09;

/// Which blocks belong to another one. Each says it in a number, which Framework II has two bytes nearer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Link {
    /// What a frame or a cell is in.
    Parent = 0x0a,
    /// Its formula, or its program.
    Program = 0x0e,
    /// Its name.
    Label = 0x1e,
    /// How it is printed.
    Options = 0x3e,
}

/// Where Framework II says how far tab stops are apart in a frame.
const EARLY_TAB: usize = 0x47;

/// The blocks of a file by their numbers.
pub(crate) struct Frames<'a> {
    pub(crate) is_early: bool,
    blocks: HashMap<u16, Block<'a>>,
    /// Whether some have the same number, of which the first one counts, or say that they are longer than they are.
    pub(crate) is_damaged: bool,
}

impl<'a> Frames<'a> {
    pub(crate) fn new(file: &'a File<'_>, budget: &mut Budget) -> Result<Frames<'a>, Error> {
        let mut frames = Frames { is_early: file.is_early(), blocks: HashMap::new(), is_damaged: false };
        for block in file.blocks() {
            budget.memory(2 * size_of::<(u16, Block<'_>)>())?;
            let size = match block.kind {
                TEXT | TEXT_CELL | NUMBER_CELL | STRING | NAME => 1,
                FRAMES | OUTLINE | ROW | SHEET | LIBRARY => 2,
                _ => 0,
            };
            let end = frames.start(&block) + usize::from(block.len) * size;
            frames.is_damaged |= !block.is_whole || end > block.data.len() && block.len > 0;
            frames.is_damaged |= frames.blocks.contains_key(&block.number);
            frames.blocks.entry(block.number).or_insert(block);
        }
        Ok(frames)
    }

    pub(crate) fn get(&self, number: u16) -> Option<Block<'a>> {
        self.blocks.get(&number).copied()
    }

    /// Where the content of a block begins in it.
    fn start(&self, block: &Block<'_>) -> usize {
        if !self.is_early {
            return word(block.data, 8).into();
        }
        match block.kind {
            TEXT | GRAPH | FRAMES | FORMS | OUTLINE | SHEET | LIBRARY => 0x50,
            TEXT_CELL => 0x12,
            NUMBER_CELL => 0x1c,
            OPTIONS => 0x08,
            _ => 0x0a,
        }
    }

    fn content(&self, block: &Block<'a>, len: usize) -> &'a [u8] {
        let rest = block.data.get(self.start(block)..).unwrap_or_default();
        &rest[..len.min(rest.len())]
    }

    /// The letters and codes in a block.
    pub(crate) fn text(&self, block: &Block<'a>) -> &'a [u8] {
        self.content(block, block.len.into())
    }

    /// The numbers in a block, most of them those of other blocks.
    pub(crate) fn numbers(&self, block: &Block<'a>) -> impl ExactSizeIterator<Item = u16> + Clone + use<'a> {
        let numbers = self.content(block, 2 * usize::from(block.len)).as_chunks::<2>().0;
        numbers.iter().map(|&number| u16::from_le_bytes(number))
    }

    pub(crate) fn linked(&self, block: &Block<'_>, link: Link) -> Option<Block<'a>> {
        self.get(word(block.data, link as usize - if self.is_early { 2 } else { 0 }))
    }

    /// The widths of the columns of a sheet.
    pub(crate) fn widths(&self, sheet: &Block<'_>) -> Option<Block<'a>> {
        self.get(word(sheet.data, if self.is_early { 0x0a } else { 0x60 }))
    }

    /// Along which edge the letters of a cell are: 0 as is usual for what it is, 1 left, 2 in the middle, 3 right.
    pub(crate) fn edge(&self, cell: &Block<'_>) -> u8 {
        cell.data.get(if self.is_early { 0x0f } else { 0x11 }).map_or(0, |bits| bits >> 6)
    }

    /// The ruler of the first paragraph of a frame, and how far tab stops are apart if its rulers do not say it.
    pub(crate) fn rulers(&self, block: &Block<'_>) -> (Option<Ruler>, u8) {
        let ruler = ruler_before(block.data, self.start(block), self.is_early);
        let tab = if self.is_early { block.data.get(EARLY_TAB).copied().unwrap_or(0) } else { 0 };
        (ruler, tab)
    }
}
