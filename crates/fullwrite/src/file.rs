//! A file: its pieces, by the tables at its end.

use std::borrow::Cow;

use docmeleon_core::{Budget, Error};

/// The last bytes, which say where the tables are.
const END: usize = 38;
/// What is between the second table and the end of the file.
const AFTER_TABLES: usize = 152;
const BLOCK: usize = 10;
const PIECE: usize = 22;

/// The bytes at a place, if all of them are there.
pub(crate) fn bytes<const N: usize>(data: &[u8], at: usize) -> Option<[u8; N]> {
    data.get(at..)?.first_chunk().copied()
}

pub(crate) fn u16_at(data: &[u8], at: usize) -> Option<u16> {
    bytes(data, at).map(u16::from_be_bytes)
}

pub(crate) fn u32_at(data: &[u8], at: usize) -> Option<u32> {
    bytes(data, at).map(u32::from_be_bytes)
}

/// Where the tables of a file are.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Tables {
    blocks: usize,
    pieces: usize,
    /// The numbers of three pieces: what the document says of itself, the list of its things, and what those are.
    special: [u16; 3],
}

impl Tables {
    fn new(data: &[u8]) -> Option<Tables> {
        let end = data.len().checked_sub(END)?;
        let number = |at: usize| u32_at(data, end + at).map(|number| number as usize);
        let (pieces, pieces_len, blocks, blocks_len) = (number(0)?, number(4)?, number(8)?, number(12)?);
        let special = [16, 18, 20].map(|at| u16_at(data, end + at).unwrap_or(u16::MAX));
        let fits = blocks.checked_add(blocks_len)? == pieces
            && pieces.checked_add(pieces_len)?.checked_add(AFTER_TABLES)? == data.len()
            && blocks_len % BLOCK == 0
            && pieces_len % PIECE == 0
            && special.iter().all(|&piece| usize::from(piece) < pieces_len / PIECE);
        fits.then_some(Tables { blocks, pieces, special })
    }
}

/// Whether these are the bytes of a document of FullWrite.
pub fn is_fullwrite(data: &[u8]) -> bool {
    Tables::new(data).is_some()
}

/// A file, with where its pieces are.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct File<'a> {
    data: Cow<'a, [u8]>,
    tables: Tables,
}

impl<'a> File<'a> {
    /// Takes a file, if it is one of FullWrite.
    pub fn parse(data: &'a [u8]) -> Result<File<'a>, Error> {
        let tables = Tables::new(data).ok_or(Error::NotThisFormat)?;
        Ok(File { data: Cow::Borrowed(data), tables })
    }

    /// The bytes of the file.
    pub fn to_bytes(&self) -> Vec<u8> {
        self.data.to_vec()
    }

    /// What the document says of itself.
    pub(crate) fn about(&self) -> u16 {
        self.tables.special[0]
    }

    /// The list of its things, and what those are.
    pub(crate) fn lists(&self) -> [u16; 2] {
        [self.tables.special[1], self.tables.special[2]]
    }

    /// How many pieces there are.
    pub(crate) fn count(&self) -> u16 {
        let len = self.data.len() - AFTER_TABLES - self.tables.pieces;
        u16::try_from(len / PIECE).unwrap_or(u16::MAX)
    }

    /// Where the blocks start that the pieces are made of, and where the last one ends, in the order in which they are in the file.
    pub(crate) fn starts(&self, budget: &mut Budget) -> Result<Vec<usize>, Error> {
        let table = &self.data[self.tables.blocks..self.tables.pieces];
        budget.memory((table.len() / BLOCK + 1) * size_of::<usize>())?;
        budget.work(table.len())?;
        let starts =
            table.as_chunks::<BLOCK>().0.iter().filter_map(|block| u32_at(block, 0)).map(|at| at as usize);
        let mut starts: Vec<usize> = starts.filter(|&at| at < self.tables.blocks).collect();
        starts.push(self.tables.blocks);
        starts.sort_unstable();
        Ok(starts)
    }

    /// A piece, joined from its blocks; `starts` is what [`File::starts`] gives. One that is not there has nothing.
    pub(crate) fn piece(
        &self,
        number: u16,
        starts: &[usize],
        budget: &mut Budget,
    ) -> Result<Cow<'_, [u8]>, Error> {
        let index = |at: usize| u16_at(&self.data, at).filter(|&index| index < 0x8000).map(usize::from);
        let entry = self.tables.pieces + usize::from(number) * PIECE;
        let mut next = index(entry).filter(|_| entry + PIECE + AFTER_TABLES <= self.data.len());
        let mut piece = Cow::Borrowed(&[][..]);
        let mut left = (self.tables.pieces - self.tables.blocks) / BLOCK;
        while let Some(block) = next.map(|block| self.tables.blocks + block * BLOCK) {
            let Some(rest) = left.checked_sub(1).filter(|_| block + BLOCK <= self.tables.pieces) else {
                break;
            };
            left = rest;
            next = index(block + 4);
            let start = u32_at(&self.data, block).map_or(usize::MAX, |at| at as usize);
            let Some(&end) = starts.get(starts.partition_point(|&other| other <= start)) else { continue };
            let bytes = &self.data[start..end];
            budget.work(1 + bytes.len() / 16)?;
            if piece.is_empty() {
                piece = Cow::Borrowed(bytes);
            } else {
                budget.memory(piece.len() + bytes.len())?;
                piece.to_mut().extend(bytes);
            }
        }
        Ok(piece)
    }
}
