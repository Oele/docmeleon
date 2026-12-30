//! The pictures: copies of the screen of the Atari, packed in blocks of 16 by 16 dots.

use docmeleon_core::{Budget, Error};
use docmeleon_packing::bitmap::Bitmap;

use crate::file::{long, word};

/// How long the head of a picture is, and what is in it: its size in dots and in blocks, how many bytes say how the blocks are packed
/// and how many they have, and the pattern.
const HEAD: usize = 64;
const SIZES: [usize; 4] = [0x24, 0x26, 0x28, 0x2a];
const LENS: [usize; 2] = [0x2c, 0x30];
const PATTERN: usize = 0x34;
/// How many dots a block has on a side, and how many blocks a picture can have there. All that we saw have 40 by 25.
const BLOCK: u16 = 16;
const MOST: u16 = 256;

/// The size of a picture in dots.
pub(crate) fn size(data: &[u8]) -> [u16; 2] {
    [word(data, SIZES[0]), word(data, SIZES[1])]
}

/// Makes a bitmap of Windows of a picture, or nothing if it is damaged.
pub(crate) fn unpack(data: &[u8], budget: &mut Budget) -> Result<Option<Vec<u8>>, Error> {
    let [width, height, columns, rows] = SIZES.map(|at| word(data, at));
    let fits = |dots: u16, blocks: u16| blocks <= MOST && (1..=blocks * BLOCK).contains(&dots);
    if !fits(width, columns) || !fits(height, rows) {
        return Ok(None);
    }
    let [bits, bytes] = LENS.map(|at| usize::try_from(long(data, at)).unwrap_or(usize::MAX));
    let packed = data.get(HEAD..).and_then(|rest| rest.split_at_checked(bits));
    let Some((bits, Some(bytes))) = packed.map(|(bits, rest)| (bits, rest.get(..bytes))) else {
        return Ok(None);
    };
    let row = columns * BLOCK / 8;
    let len = usize::from(row) * usize::from(rows * BLOCK);
    budget.memory(len)?;
    budget.work(len + bytes.len())?;
    let mut dots = vec![0; len];
    if blocks(bits, bytes, row.into(), &mut dots).is_none() {
        return Ok(None);
    }
    // All of it is combined with a pattern, that of the desktop for one: a byte for each second row. Here black is 1, and there 0.
    for (at, line) in dots.chunks_mut(row.into()).enumerate() {
        let pattern = data[PATTERN + at % 2];
        line.iter_mut().for_each(|byte| *byte = !(*byte ^ pattern));
    }
    let bitmap = Bitmap { width, height, row, planes: 1, bits: 1, data: &dots };
    budget.memory(bitmap.dib_len())?;
    budget.work(bitmap.dib_len())?;
    Ok(Some(bitmap.to_dib()))
}

/// Unpacks the blocks. A bit says whether there is something in a row of them, and one for each block of it whether there is in that. Two
/// more say how it is packed.
fn blocks(bits: &[u8], bytes: &[u8], row: usize, dots: &mut [u8]) -> Option<()> {
    let mut bits = bits.iter().flat_map(|byte| (0..8).rev().map(move |bit| byte >> bit & 1 != 0));
    let mut bytes = bytes.iter().copied();
    for lines in dots.chunks_mut(row * usize::from(BLOCK)) {
        if !bits.next()? {
            continue;
        }
        for column in (0..row).step_by(2) {
            if !bits.next()? {
                continue;
            }
            let mut block = [[0_u8; 2]; BLOCK as usize];
            // How far above a row the one is that it is combined with.
            let above = match [bits.next()?, bits.next()?] {
                [true, true] => {
                    for byte in block.as_flattened_mut() {
                        *byte = bytes.next()?;
                    }
                    0
                }
                [two, one] => {
                    let quarters = [bits.next()?, bits.next()?, bits.next()?, bits.next()?];
                    for (at, _) in quarters.iter().enumerate().filter(|(_, has_any)| **has_any) {
                        // Which of its eight bytes are not nought.
                        let mask = bytes.next()?;
                        for y in (0..8).filter(|y| mask << y & 0x80 != 0) {
                            block[at / 2 * 8 + y][at % 2] = bytes.next()?;
                        }
                    }
                    2 * usize::from(two) + usize::from(one)
                }
            };
            if above > 0 {
                for y in above..block.len() {
                    let [left, right] = block[y - above];
                    block[y][0] ^= left;
                    block[y][1] ^= right;
                }
            }
            for (line, dots) in lines.chunks_mut(row).zip(block) {
                line[column..column + 2].copy_from_slice(&dots);
            }
        }
    }
    Some(())
}
