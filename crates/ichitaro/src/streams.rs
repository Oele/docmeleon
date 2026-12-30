//! What is in the streams of a newer file: texts, and lists of records.

use docmeleon_core::{Budget, Error};

use crate::bytes::{from, high_long, high_word};

/// The head of a stream that has several texts in blocks.
const BLOCKS: &[u8] = b"SsmgV.01";
/// The head of a text.
const TEXT: &[u8] = b"TextV.01";
/// The head of a list of the pieces of a long text. These have no heads.
const PIECES: &[u8] = b"QLSTV.01";

/// A text: its units, and where the looks change.
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct Text {
    pub(crate) units: Vec<u16>,
    /// The bytes that say how the looks change.
    pub(crate) changes: Vec<u8>,
}

/// The texts of a stream, each with its number. Nothing if it is no stream of texts.
pub(crate) fn texts(data: &[u8], budget: &mut Budget) -> Result<Option<Vec<(u32, Text)>>, Error> {
    /// How long the head is before the blocks.
    const HEAD: usize = 20;
    if !data.starts_with(BLOCKS) {
        return Ok(None);
    }
    let [count, size, blocks] = [8, 12, 16].map(|at| high_long(data, at) as usize);
    let Some(list) = size.checked_mul(blocks).and_then(|room| data.get(HEAD.checked_add(room)?..)) else {
        return Ok(None);
    };
    let number = |at: usize| high_long(list, 4 * at) as usize;
    let mut own_parts: Vec<(u32, Vec<u8>)> = Vec::new();
    let mut at = 0;
    for _ in 0..count {
        if 4 * at >= list.len() {
            break;
        }
        let (length, own) = (number(at + 2), number(at + 3));
        let own = own.min(list.len() / 4);
        budget.work(own + 1)?;
        let mut bytes = Vec::new();
        for block in at + 5..at + 5 + own {
            let place = number(block).checked_mul(size).and_then(|place| place.checked_add(HEAD));
            let block = from(data, place.unwrap_or(usize::MAX), size);
            budget.memory(block.len())?;
            bytes.extend_from_slice(block);
        }
        bytes.truncate(length);
        budget.memory(size_of::<(u32, Vec<u8>)>())?;
        own_parts.push((number(at) as u32, bytes));
        at += 5 + own;
    }
    let mut all = Vec::new();
    for (number, bytes) in &own_parts {
        let mut text = Text::default();
        if bytes.starts_with(TEXT) {
            text.add(high_long(bytes, 8), bytes.get(12..).unwrap_or_default(), budget)?;
        } else if bytes.starts_with(PIECES) {
            // How long each is, and its number.
            for piece in 0..(high_long(bytes, 8) as usize).min(own_parts.len()) {
                budget.work(own_parts.len())?;
                let [length, piece] = [12, 16].map(|at| high_long(bytes, at + 8 * piece));
                if let Some((_, bytes)) = own_parts.iter().find(|(own, _)| own == &piece) {
                    text.add(length, bytes, budget)?;
                }
            }
        } else {
            continue;
        }
        all.push((*number, text));
    }
    Ok(Some(all))
}

impl Text {
    /// Adds units, and the changes behind them.
    fn add(&mut self, count: u32, data: &[u8], budget: &mut Budget) -> Result<(), Error> {
        let (units, changes) = data.split_at((count as usize).saturating_mul(2).min(data.len()));
        budget.memory(data.len())?;
        self.units.extend(units.as_chunks::<2>().0.iter().map(|&pair| u16::from_be_bytes(pair)));
        self.changes.extend_from_slice(changes);
        Ok(())
    }
}

/// The things in a stretch of records: each has a number and its length, and what it says.
pub(crate) fn things(data: &[u8]) -> impl Iterator<Item = (u16, &[u8])> {
    let mut rest = data;
    std::iter::from_fn(move || {
        let (tag, length) = (high_word(rest, 0), usize::from(high_word(rest, 2)));
        let own = rest.get(4..4 + length)?;
        if tag == 0 && length == 0 {
            return None;
        }
        rest = &rest[4 + length..];
        Some((tag, own))
    })
}

/// Numbers of which each is there only if a bit says so: the bits, and how long the number of each is.
pub(crate) fn fields<const N: usize>(data: &[u8], sizes: [usize; N]) -> [Option<u32>; N] {
    let bits = data.first().copied().unwrap_or_default();
    let mut at = 1;
    let mut bit = 0;
    sizes.map(|size| {
        let is_there = bits >> bit & 1 != 0 && size > 0;
        bit += 1;
        if !is_there {
            return None;
        }
        let own = data.get(at..at + size)?;
        at += size;
        Some(own.iter().fold(0, |number, &byte| number << 8 | u32::from(byte)))
    })
}
