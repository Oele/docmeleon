//! The pictures in a file: bitmaps of OS/2 with the head of a file, or several of these for different screens.

use docmeleon_core::{Budget, Error};
use docmeleon_text::{Picture, PictureKind};

use crate::file::{long, word};

/// How long the head of a bitmap's file is, and that of an entry in a file with several.
const FILE_HEAD: usize = 14;

/// The best bitmap of those in the bytes of a file, as other formats have it: its head, its colours and its dots, without a gap.
pub(crate) fn dib(file: &[u8], budget: &mut Budget) -> Result<Option<Picture>, Error> {
    let mut best: Option<(usize, usize)> = None;
    if file.starts_with(b"BA") {
        // Each entry says where the next one is.
        let mut at = 0;
        while file.get(at..).is_some_and(|rest| rest.starts_with(b"BA")) {
            budget.work(1)?;
            let bitmap = at + FILE_HEAD;
            if let Some((_, bits, _)) = shape(file, bitmap)
                && best.is_none_or(|best| best.0 < bits)
            {
                best = Some((bits, bitmap));
            }
            let next = long(file, at + 6) as usize;
            if next <= at {
                break;
            }
            at = next;
        }
    } else if shape(file, 0).is_some() {
        best = Some((0, 0));
    }
    let Some((_, at)) = best else { return Ok(None) };
    let Some((head, _, rows)) = shape(file, at) else { return Ok(None) };
    let start = at + FILE_HEAD;
    let (Some(head), Some(rows)) = (file.get(start..start + head), file.get(rows)) else { return Ok(None) };
    budget.memory(head.len() + rows.len())?;
    Ok(Some(Picture { kind: PictureKind::Dib, data: [head, rows].concat().into() }))
}

/// Header and palette length, colour depth, and the range occupied by this bitmap's pixels.
fn shape(file: &[u8], at: usize) -> Option<(usize, usize, std::ops::Range<usize>)> {
    let info = file.get(at..)?.strip_prefix(b"BM")?.get(FILE_HEAD - 2..)?;
    let len = long(info, 0) as usize;
    let (bits, used, color) = match len {
        12 => (word(info, 10), 0, 3),
        16..=64 => (word(info, 14), if len >= 36 { long(info, 32) as usize } else { 0 }, 4),
        _ => return None,
    };
    let bits = usize::from(bits);
    let all = if bits <= 8 { 1 << bits } else { 0 };
    let colors = if used == 0 || bits > 8 { all } else { used.min(all) };
    let start = long(file, at + 10) as usize;
    let end = if len < 20 || long(info, 16) == 0 {
        let (width, height) = if len == 12 {
            (usize::from(word(info, 4)), usize::from(word(info, 6)))
        } else {
            (long(info, 4) as usize, long(info, 8).cast_signed().unsigned_abs() as usize)
        };
        let stride = width.checked_mul(bits)?.div_ceil(32).checked_mul(4)?;
        start.checked_add(stride.checked_mul(height)?)?
    } else {
        // A compressed bitmap can give its byte count directly.
        let count = long(info, 20) as usize;
        if count == 0 { file.len() } else { start.checked_add(count)? }
    };
    (end <= file.len()).then_some((len + color * colors, bits, start..end))
}
