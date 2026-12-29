//! Bitmaps of Windows for any screen (Microsoft, [MS-WMF], section 2.2.2.9 and those it names).

use docmeleon_core::{Budget, Error};

use crate::bytes::Bytes;
use crate::draw::{Blend, Drawing};
use crate::image::{BLACK, Dot, Dots, Image};
use crate::shape::{Matrix, Rect};

/// A bitmap, and whether its rows began at the bottom, from where places in it are counted then.
pub(crate) struct Dib {
    pub(crate) image: Image,
    pub(crate) is_from_below: bool,
}

/// Draws one that is a picture by itself.
pub(crate) fn draw(data: &[u8], out: &mut Drawing) -> Result<(), Error> {
    let data = data.strip_prefix(b"BM").and_then(|file| file.get(12..)).unwrap_or(data);
    let head = Head::read(data, None).ok_or(Error::NotThisFormat)?;
    if head.packing % 3 == 0 && head.rows.len() < head.row_len().saturating_mul(head.height) {
        out.damage();
    }
    let sides = [head.width, head.height].map(|dots| dots as f64);
    out.frame = Rect::of([0.0; 2], sides);
    out.per_inch = Some(head.per_metre.map(|per| {
        let per_inch = f64::from(per) * 0.0254;
        // Many say 0, and some say nonsense. Then they are dots of a screen.
        if (10.0..=10_000.0).contains(&per_inch) { per_inch } else { 96.0 }
    }));
    if let Some(dib) = read(data, None, &mut out.budget)? {
        out.image(dib.image, Matrix::SAME, Blend::Over)?;
    }
    Ok(())
}

/// Reads one. If its colours are numbers of a palette, `palette` is that. Rows that are not there are black.
pub(crate) fn read(data: &[u8], palette: Option<&[Dot]>, budget: &mut Budget) -> Result<Option<Dib>, Error> {
    let Some(head) = Head::read(data, palette) else { return Ok(None) };
    let (width, height) = (head.width, head.height);
    let mut image = if head.bits <= 8 {
        Image::few(width, height, head.colors.clone(), budget)?
    } else {
        Image::full(width, height, budget)?
    };
    budget.work(head.rows.len())?;
    if matches!(head.packing, 1 | 2) {
        if let Dots::Few(numbers, _) = &mut image.dots {
            head.unpack(numbers);
        }
        return Ok(Some(Dib { image, is_from_below: true }));
    }
    let row_len = head.row_len();
    for (at, row) in head.rows.chunks(row_len).take(height).enumerate() {
        let y = if head.is_from_below { height - 1 - at } else { at };
        match &mut image.dots {
            Dots::Few(numbers, _) => {
                let mask = ((1_u16 << head.bits) - 1) as u8;
                for (x, number) in numbers[y * width..][..width].iter_mut().enumerate() {
                    let byte = row.get(x * head.bits / 8).copied().unwrap_or(0);
                    *number = byte >> (8 - head.bits - x * head.bits % 8) & mask;
                }
            }
            Dots::Full(dots) => {
                let len = head.bits / 8;
                for (dot, bytes) in dots[y * width..][..width].iter_mut().zip(row.chunks_exact(len)) {
                    *dot = if len == 3 {
                        [bytes[2], bytes[1], bytes[0], 255]
                    } else {
                        let n = bytes.iter().rev().fold(0, |n, &byte| n << 8 | u32::from(byte));
                        let [r, g, b] = head.masks.map(|mask| part(n, mask));
                        [r, g, b, 255]
                    };
                }
            }
            Dots::Jpeg(_) => {}
        }
    }
    Ok(Some(Dib { image, is_from_below: head.is_from_below }))
}

/// The part of a dot that a mask tells, as a byte.
fn part(n: u32, mask: u32) -> u8 {
    if mask == 0 {
        return 0;
    }
    let shift = mask.trailing_zeros();
    let most = u64::from(mask >> shift);
    (u64::from((n & mask) >> shift) * 255 / most) as u8
}

struct Head<'a> {
    width: usize,
    height: usize,
    is_from_below: bool,
    bits: usize,
    packing: u32,
    /// How many dots go in a metre, across and down; 0 if it does not say so.
    per_metre: [u32; 2],
    /// Where red, green and blue are.
    masks: [u32; 3],
    colors: Vec<Dot>,
    rows: &'a [u8],
}

impl<'a> Head<'a> {
    fn read(data: &'a [u8], palette: Option<&[Dot]>) -> Option<Head<'a>> {
        let mut bytes = Bytes::new(data);
        let len = bytes.little_long()? as usize;
        let mut packing = 0;
        let mut count = 0;
        let mut per_metre = [0; 2];
        let (width, height, bits);
        if len == 12 {
            (width, height) = (i32::from(bytes.little()?), i32::from(bytes.little_signed()?));
            bytes.little()?;
            bits = usize::from(bytes.little()?);
        } else {
            (width, height) = (bytes.little_long()?.cast_signed(), bytes.little_long()?.cast_signed());
            bytes.little()?;
            bits = usize::from(bytes.little()?);
            packing = bytes.little_long()?;
            bytes.take(4)?;
            per_metre = [bytes.little_long()?, bytes.little_long()?];
            count = bytes.little_long()? as usize;
        }
        let is_known =
            matches!((packing, bits), (0, 1 | 4 | 8 | 16 | 24 | 32) | (1, 8) | (2, 4) | (3, 16 | 32));
        if !is_known || width <= 0 || height == 0 || len < 12 {
            return None;
        }
        let mut masks = if bits == 16 { [0x7c00, 0x3e0, 0x1f] } else { [0xff_0000, 0xff00, 0xff] };
        bytes.at = len;
        if packing == 3 {
            // They are in a longer header, or after a short one.
            bytes.at = 40;
            for mask in &mut masks {
                *mask = bytes.little_long()?;
            }
            bytes.at = bytes.at.max(len);
        }
        let mut colors = Vec::new();
        if bits <= 8 {
            let most = 1 << bits;
            let count = if count == 0 || count > most { most } else { count };
            for _ in 0..count {
                colors.push(if let Some(palette) = palette {
                    palette.get(usize::from(bytes.little()?)).copied().unwrap_or(BLACK)
                } else {
                    let bgr = bytes.take(3)?;
                    if len != 12 {
                        bytes.byte()?;
                    }
                    [bgr[2], bgr[1], bgr[0], 255]
                });
            }
            colors.resize(most, BLACK);
        } else {
            bytes.take(count.min(256) * if palette.is_some() { 2 } else { 4 })?;
        }
        Some(Head {
            width: width as usize,
            height: height.unsigned_abs() as usize,
            is_from_below: height > 0,
            bits,
            packing,
            per_metre,
            masks,
            colors,
            rows: bytes.rest(),
        })
    }

    /// How many bytes a row has that is not packed.
    fn row_len(&self) -> usize {
        (self.width * self.bits).div_ceil(32) * 4
    }

    /// Rows packed as how often a number comes, or numbers as they are after a zero.
    fn unpack(&self, numbers: &mut [u8]) {
        let mut bytes = Bytes::new(self.rows);
        let (mut x, mut y) = (0, 0);
        let mut put = |x: &mut usize, y: usize, number: u8| {
            if *x < self.width && y < self.height {
                numbers[(self.height - 1 - y) * self.width + *x] = number;
            }
            *x += 1;
        };
        // Two numbers in a byte, the first in its upper half.
        let half = |byte: u8, at: usize| if at.is_multiple_of(2) { byte >> 4 } else { byte & 15 };
        let is_four = self.packing == 2;
        while let (Some(count), Some(what)) = (bytes.byte(), bytes.byte()) {
            match (count, what) {
                (0, 0) => (x, y) = (0, y + 1),
                (0, 1) => return,
                (0, 2) => {
                    let (Some(right), Some(up)) = (bytes.byte(), bytes.byte()) else { return };
                    (x, y) = (x + usize::from(right), y + usize::from(up));
                }
                (0, count) => {
                    let count = usize::from(count);
                    let len = if is_four { count.div_ceil(2) } else { count };
                    let Some(own) = bytes.take(len) else { return };
                    for at in 0..count {
                        put(&mut x, y, if is_four { half(own[at / 2], at) } else { own[at] });
                    }
                    bytes.at += len % 2;
                }
                (count, what) => {
                    for at in 0..usize::from(count) {
                        put(&mut x, y, if is_four { half(what, at) } else { what });
                    }
                }
            }
            if y >= self.height {
                return;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use docmeleon_core::Limits;

    use super::*;

    fn dib(width: i32, height: i32, bits: u16, packing: u32, rest: &[u8]) -> Vec<u8> {
        let mut out = Vec::new();
        for n in [40, width, height, 1 | i32::from(bits) << 16, packing as i32, 0, 0, 0, 0, 0] {
            out.extend(n.to_le_bytes());
        }
        out.extend(rest);
        out
    }

    fn dots(data: &[u8]) -> Vec<Dot> {
        let image = read(data, None, &mut Budget::new(&Limits::default())).unwrap().unwrap().image;
        (0..image.width * image.height).map(|at| image.dot(at % image.width, at / image.width)).collect()
    }

    #[test]
    fn rows_from_below_and_above() {
        let rows = [255, 0, 0, 0, 0, 255, 0, 0];
        let (red, blue) = ([255, 0, 0, 255], [0, 0, 255, 255]);
        // Three bytes for a dot and one to fill up.
        assert_eq!(dots(&dib(1, 2, 24, 0, &rows)), [[0, 255, 0, 255], blue]);
        assert_eq!(dots(&dib(1, -2, 24, 0, &rows)), [blue, [0, 255, 0, 255]]);
        assert_eq!(dots(&dib(2, 1, 16, 0, &[0, 0x7c, 0x1f, 0])), [red, blue]);
        let masks = [0, 0xf8, 0, 0, 0xe0, 7, 0, 0, 0x1f, 0, 0, 0];
        assert_eq!(dots(&dib(2, 1, 16, 3, &[&masks[..], &[0, 0xf8, 0x1f, 0]].concat())), [red, blue]);
    }

    #[test]
    fn packed_rows() {
        let mut colors: Vec<u8> = (0..=255).flat_map(|n| [n, n, n, 0]).collect();
        let grey = |n: u8| [n, n, n, 255];
        // Two of 7, then 1, 2, 3 as they are and a byte to fill up, the end of the row; one of 9 and the end.
        let rows = [2, 7, 0, 3, 1, 2, 3, 0, 0, 0, 1, 9, 0, 1];
        let expected = [9, 0, 0, 0, 0, 7, 7, 1, 2, 3].map(grey);
        assert_eq!(dots(&dib(5, 2, 8, 1, &[&colors[..], &rows].concat())), expected);
        colors.truncate(64);
        let rows = [3, 0x12, 0, 3, 0x34, 0x50, 0, 1];
        assert_eq!(dots(&dib(6, 1, 4, 2, &[&colors[..], &rows].concat())), [1, 2, 1, 3, 4, 5].map(grey));
    }
}
