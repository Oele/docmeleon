//! Data that was packed with the "implode" of PKWARE's Data Compression Library.
//!
//! The first byte says whether letters have codes, which no file of Word Pro has, and the second how many bits of a distance are
//! written as they are. Then come bits, the lowest of each byte first: 0 and eight bits are a letter, 1 and two codes a piece of what
//! came before, by its length and by how far back it is.

use docmeleon_core::{Budget, Error};

/// How many bits the codes of symbols have, and how many symbols after each other have so many.
const LENGTH_BITS: [(u8, u8); 6] = [(2, 1), (3, 3), (4, 3), (5, 4), (6, 3), (7, 2)];
const DISTANCE_BITS: [(u8, u8); 7] = [(2, 1), (4, 2), (5, 4), (6, 15), (7, 16), (7, 10), (8, 16)];
/// The first length of each symbol, and how many bits are added to it.
const LENGTHS: [(u16, u8); 16] = [
    (3, 0),
    (2, 0),
    (4, 0),
    (5, 0),
    (6, 0),
    (7, 0),
    (8, 0),
    (9, 0),
    (10, 1),
    (12, 2),
    (16, 3),
    (24, 4),
    (40, 5),
    (72, 6),
    (136, 7),
    (264, 8),
];
/// The length that ends the data.
const END: usize = 519;
const LONGEST: usize = 9;

/// Codes in which a symbol with fewer bits comes first, and of those with as many the first symbol. Their bits are written as the
/// opposite of what they are.
struct Codes {
    /// How many symbols have a code of each length.
    counts: [u16; LONGEST],
    symbols: Vec<u8>,
}

impl Codes {
    fn new(bits: &[(u8, u8)]) -> Codes {
        let mut counts = [0; LONGEST];
        let lengths = bits.iter().flat_map(|&(bits, times)| std::iter::repeat_n(bits, usize::from(times)));
        let mut symbols: Vec<(u8, u8)> = lengths.zip(0..).collect();
        symbols.sort_unstable();
        for &(length, _) in &symbols {
            counts[usize::from(length)] += 1;
        }
        Codes { counts, symbols: symbols.into_iter().map(|(_, symbol)| symbol).collect() }
    }

    fn read(&self, bits: &mut Bits<'_>) -> Option<usize> {
        let (mut code, mut first, mut before) = (0, 0, 0);
        for &count in &self.counts[1..] {
            code |= 1 - bits.take(1)?;
            if code < first + count {
                return self.symbols.get(usize::from(before + code - first)).map(|&symbol| symbol.into());
            }
            before += count;
            first = (first + count) << 1;
            code <<= 1;
        }
        None
    }
}

struct Bits<'a> {
    data: &'a [u8],
    /// Bits that were taken from the data and are not used yet, and how many.
    held: u32,
    count: u32,
}

impl Bits<'_> {
    /// The next bits, no more than 16 of them.
    fn take(&mut self, count: u32) -> Option<u16> {
        while self.count < count {
            let (&byte, rest) = self.data.split_first()?;
            self.held |= u32::from(byte) << self.count;
            self.count += 8;
            self.data = rest;
        }
        let taken = self.held & ((1 << count) - 1);
        self.held >>= count;
        self.count -= count;
        Some(taken as u16)
    }
}

/// Unpacks data, as far as it goes, and says whether it was whole.
pub(crate) fn explode(data: &[u8], budget: &mut Budget) -> Result<(Vec<u8>, bool), Error> {
    let mut out = Vec::new();
    let [0, window @ 4..=6, rest @ ..] = data else { return Ok((out, false)) };
    let mut bits = Bits { data: rest, held: 0, count: 0 };
    let codes = [Codes::new(&LENGTH_BITS), Codes::new(&DISTANCE_BITS)];
    budget.work(data.len())?;
    let is_whole = loop {
        let Some(next) = piece(&mut bits, &codes, u32::from(*window)) else { break false };
        match next {
            Piece::Letter(letter) => {
                budget.memory(1)?;
                out.push(letter);
            }
            Piece::Again { len: END, .. } => break true,
            Piece::Again { len, back } => {
                budget.memory(len)?;
                budget.work(len)?;
                let Some(from) = out.len().checked_sub(back) else { break false };
                for at in from..from + len {
                    out.push(out[at]);
                }
            }
        }
    };
    Ok((out, is_whole))
}

enum Piece {
    Letter(u8),
    Again { len: usize, back: usize },
}

fn piece(bits: &mut Bits<'_>, [lengths, distances]: &[Codes; 2], window: u32) -> Option<Piece> {
    if bits.take(1)? == 0 {
        return Some(Piece::Letter(bits.take(8)? as u8));
    }
    let (first, more) = LENGTHS[lengths.read(bits)?];
    let len = usize::from(first + bits.take(more.into())?);
    if len == END {
        return Some(Piece::Again { len, back: 0 });
    }
    let low = if len == 2 { 2 } else { window };
    let back = distances.read(bits)? << low;
    Some(Piece::Again { len, back: back + usize::from(bits.take(low)?) + 1 })
}

#[cfg(test)]
mod tests {
    use docmeleon_core::{Budget, Limits};

    use super::*;

    fn unpacked(data: &[u8], memory: u64) -> Result<(Vec<u8>, bool), Error> {
        explode(data, &mut Budget::new(&Limits { memory, ..Limits::default() }))
    }

    #[test]
    fn the_example_of_the_description() {
        let packed = [0x00, 0x04, 0x82, 0x24, 0x25, 0x8f, 0x80, 0x7f];
        let text = b"AIAIAIAIAIAIA".to_vec();
        assert_eq!(unpacked(&packed, 1000), Ok((text.clone(), true)));
        assert_eq!(unpacked(&packed, 12), Err(Error::Limit(docmeleon_core::Limit::Memory)));
        assert_eq!(unpacked(&packed[..7], 1000), Ok((text, false)));
        assert_eq!(unpacked(&[1, 4, 0], 1000), Ok((Vec::new(), false)));
        // A piece from before the start.
        assert_eq!(unpacked(&[0, 4, 0xff, 0xff, 0xff], 1000).map(|(text, _)| text), Ok(Vec::new()));
    }
}
