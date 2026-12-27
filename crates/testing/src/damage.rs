//! Damaged files.

use crate::Random;

/// A file with some damage: bytes changed, taken out, doubled or put in from elsewhere, or its end cut off. `pieces` are
/// things that mean something in the format, which chance by itself would seldom make.
pub fn damage(random: &mut Random, file: &[u8], pieces: &[&[u8]]) -> Vec<u8> {
    let mut data = file.to_vec();
    for _ in 0..=random.below(6) {
        let at = random.below(data.len() + 1);
        let end = (at + 1 + random.below(40)).min(data.len());
        match random.below(7) {
            0 if at < data.len() => data[at] = random.number() as u8,
            1 if at < data.len() => data[at] ^= 1 << random.below(8),
            2 => drop(data.drain(at..end)),
            3 => {
                let part = data[at..end].to_vec();
                let to = random.below(data.len() + 1);
                data.splice(to..to, part);
            }
            4 if random.one_in(4) => data.truncate(at),
            _ if !pieces.is_empty() => {
                let piece = random.of(pieces);
                data.splice(at..at, piece.iter().copied());
            }
            _ => {}
        }
    }
    data
}
