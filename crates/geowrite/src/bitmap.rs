//! Pictures in the text. The system keeps them as a list of what to draw; those that are nothing but one bitmap are read.

use docmeleon_core::{Budget, Error};

use crate::blocks::{elements, parts};
use crate::file::{File, word};
use crate::looks::indexed;

/// What stands first in an element of the list: what to do. From here on it draws, and after the bitmaps it sets something.
const DRAWS: u8 = 0x20;
/// The bitmap itself, at a place of its own or at the last one, and the rows that did not go in it.
const BITMAP: u8 = 0x50;
const BITMAP_HERE: u8 = 0x51;
const MORE_ROWS: u8 = 0x54;
/// What turns it.
const TURN: u8 = 0x10;
const TRANSFORM: [u8; 2] = [0x13, 0x15];

/// The bits of the kind of a bitmap: how a dot is kept, and what more there is.
const DEPTH: u8 = 0x07;
const HAS_ROWS: u8 = 0x08;
const HAS_MASK: u8 = 0x10;

/// Some rows of a bitmap.
#[derive(Clone, Copy, Debug)]
struct Rows<'a>(&'a [u8]);

impl<'a> Rows<'a> {
    fn size(self) -> [usize; 2] {
        [0, 2].map(|at| word(self.0, at).into())
    }

    fn kind(self) -> u8 {
        self.0.get(5).copied().unwrap_or_default()
    }

    /// The first row, how many there are, and where they begin.
    fn place(self) -> [usize; 3] {
        if self.kind() & HAS_ROWS == 0 {
            return [0, self.size()[1], 6];
        }
        [6, 8, 12].map(|at| word(self.0, at).into())
    }

    /// Its own colors, none if it has those of the system.
    fn colors(self) -> Option<&'a [[u8; 3]]> {
        let at = usize::from(word(self.0, 14));
        if self.kind() & HAS_ROWS == 0 || at == 0 {
            return None;
        }
        let colors = self.0.get(at + 2..)?.as_chunks::<3>().0;
        Some(&colors[..colors.len().min(word(self.0, at).into())]).filter(|colors| !colors.is_empty())
    }

    /// The bytes of its rows, with this many at most. None if they are packed in a way that is not known.
    fn bytes(self, most: usize) -> Option<Vec<u8>> {
        let packed = self.0.get(self.place()[2]..).unwrap_or_default();
        match self.0.get(4)? {
            0 => Some(packed[..most.min(packed.len())].to_vec()),
            1 => Some(unpack(packed, most)),
            _ => None,
        }
    }
}

/// Rows of bytes that are the same, or are not, with how many before them.
fn unpack(mut packed: &[u8], most: usize) -> Vec<u8> {
    let mut all = Vec::with_capacity(most.min(packed.len().saturating_mul(64)));
    while let Some((&count, rest)) = packed.split_first() {
        if all.len() >= most {
            break;
        }
        packed = match count {
            0..0x80 => {
                let (same, rest) = rest.split_at(rest.len().min(usize::from(count) + 1));
                all.extend_from_slice(same);
                rest
            }
            0x80 => rest,
            _ => {
                let Some((&byte, rest)) = rest.split_first() else { break };
                all.resize(all.len() + 257 - usize::from(count), byte);
                rest
            }
        };
    }
    all.truncate(most);
    all
}

/// The picture that begins in a block as a bitmap of Windows without the header of a file. None if it is more than one bitmap, or not
/// there.
pub(crate) fn bitmap(file: &File<'_>, block: u16, budget: &mut Budget) -> Result<Option<Vec<u8>>, Error> {
    let mut rows = Vec::new();
    for part in parts(file, block, budget)? {
        for own in elements(part, budget)? {
            let Some(&what) = own.first() else { continue };
            let is_turned = |own: &[u8]| {
                let number =
                    |at: usize| (u32::from(word(own, at + 2)) << 16 | u32::from(word(own, at))).cast_signed();
                number(1) <= 0 || number(5) != 0 || number(9) != 0 || number(13) <= 0
            };
            match what {
                BITMAP | BITMAP_HERE if rows.is_empty() => {
                    rows.push(Rows(own.get(if what == BITMAP { 7 } else { 3 }..).unwrap_or_default()));
                }
                MORE_ROWS if !rows.is_empty() => rows.push(Rows(own.get(3..).unwrap_or_default())),
                DRAWS..=MORE_ROWS | TURN => return Ok(None),
                _ if TRANSFORM.contains(&what) && is_turned(own) => return Ok(None),
                _ => {}
            }
        }
    }
    let Some(first) = rows.first() else { return Ok(None) };
    let [width, height] = first.size();
    if width == 0 || height == 0 {
        return Ok(None);
    }
    let bits = match first.kind() & DEPTH {
        0 => 1,
        1 => 4,
        2 => 8,
        3 => 24,
        _ => return Ok(None),
    };
    let len = (width * bits).div_ceil(8);
    let mask = if first.kind() & HAS_MASK != 0 { width.div_ceil(8) } else { 0 };
    let row_len = len.next_multiple_of(4);

    let mut colors: Vec<[u8; 3]> = match bits {
        // What is not drawn is the paper.
        1 => vec![[255; 3], [0; 3]],
        24 => Vec::new(),
        _ => (0..1_u16 << bits).map(|number| indexed(number as u8)).collect(),
    };
    if let Some(own) = first.colors().filter(|_| bits == 4 || bits == 8) {
        for (color, own) in colors.iter_mut().zip(own) {
            *color = *own;
        }
    }
    // What the mask leaves out is as light as can be.
    let light = |(_, color): &(usize, &[u8; 3])| color.iter().map(|&part| u32::from(part)).sum::<u32>();
    let lightest = match bits {
        1 => 0,
        24 => 0xff,
        _ => colors.iter().enumerate().max_by_key(light).map_or(0, |(number, _)| number as u8),
    };
    let paper = if bits == 4 { lightest << 4 | lightest } else { lightest };

    let head = 40 + 4 * colors.len();
    budget.memory(head)?;
    budget.memory(row_len.saturating_mul(height))?;
    let mut out = Vec::with_capacity(head + row_len * height);
    for number in [40, width as u32, height as u32, 1 | (bits as u32) << 16] {
        out.extend(number.to_le_bytes());
    }
    out.resize(40, 0);
    colors.iter().for_each(|&[red, green, blue]| out.extend([blue, green, red, 0]));
    out.resize(head + row_len * height, paper);

    for part in rows
        .iter()
        .filter(|part| part.size() == [width, height] && part.kind() & DEPTH == first.kind() & DEPTH)
    {
        let [start, count, _] = part.place();
        let count = count.min(height.saturating_sub(start));
        let most = count * (mask + len);
        budget.work(most)?;
        let Some(bytes) = part.bytes(most) else { return Ok(None) };
        for (n, row) in bytes.chunks_exact(mask + len).enumerate() {
            let (mask, row) = row.split_at(mask);
            // The lowest row is the first one in what is made.
            let at = head + (height - 1 - start - n) * row_len;
            let to = &mut out[at..at + len];
            if bits == 24 {
                for (to, own) in to.as_chunks_mut::<3>().0.iter_mut().zip(row.as_chunks::<3>().0) {
                    *to = [own[2], own[1], own[0]];
                }
            } else {
                to.copy_from_slice(row);
            }
            let is_out = |dot: &usize| mask.get(dot / 8).is_some_and(|byte| byte << (dot % 8) & 0x80 == 0);
            for dot in (0..width).filter(is_out) {
                match bits {
                    1 => to[dot / 8] &= !(0x80 >> (dot % 8)),
                    4 if dot % 2 == 0 => to[dot / 2] = to[dot / 2] & 0x0f | paper & 0xf0,
                    4 => to[dot / 2] = to[dot / 2] & 0xf0 | paper & 0x0f,
                    8 => to[dot] = paper,
                    _ => to[3 * dot..3 * dot + 3].fill(paper),
                }
            }
        }
    }
    Ok(Some(out))
}
