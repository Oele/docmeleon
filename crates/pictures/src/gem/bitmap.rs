//! Bitmaps of GEM: a header of words with their highest byte first, and rows that are packed, each plane of a row by itself.

use docmeleon_core::{Budget, Error};

use super::patterns;
use crate::bytes::Bytes;
use crate::draw::{Blend, Drawing};
use crate::image::{BLACK, Dot, Dots, Image, WHITE};
use crate::shape::{Matrix, Rect};

struct Head<'d> {
    planes: usize,
    /// How long the piece is that is there again and again.
    piece: usize,
    /// How large a dot is, in thousandths of millimetres.
    dot: [u16; 2],
    width: usize,
    height: usize,
    /// Whether its numbers are kinds of grey.
    is_grey: bool,
    /// The colours that the header has more, for each number.
    colors: Option<Vec<Dot>>,
    rows: &'d [u8],
}

impl<'d> Head<'d> {
    fn read(data: &'d [u8]) -> Option<Head<'d>> {
        let word = |at: usize| Bytes { data, at: 2 * at }.big();
        let len = usize::from(word(1)?);
        let (planes, piece) = (usize::from(word(2)?), usize::from(word(3)?));
        let (width, height) = (usize::from(word(6)?), usize::from(word(7)?));
        let is_ximg = data.get(16..).is_some_and(|more| more.starts_with(b"XIMG"));
        let is_known = (u16::from(!is_ximg)..=3).contains(&word(0)?)
            && (8..=0x1000).contains(&len)
            && matches!(planes, 1..=8 | 16 | 24 | 32)
            && (1..=8).contains(&piece)
            && width > 0
            && height > 0;
        let rows = data.get(2 * len..).filter(|_| is_known)?;
        let has_colors = planes <= 8 && is_ximg && len >= 11 + (3 << planes);
        let colors = has_colors.then(|| {
            let is_paper = word(10) == Some(1);
            let words = data[22..].as_chunks::<2>().0.as_chunks::<3>().0;
            let part = |word: [u8; 2]| i16::from_be_bytes(word).clamp(0, 1000);
            // In thousandths; what is told as ink is what light has less.
            let color = |parts: &[[u8; 2]; 3]| {
                parts.map(|word| if is_paper { 1000 - part(word) } else { part(word) })
            };
            words.iter().take(1 << planes).map(|parts| patterns::color(color(parts))).collect()
        });
        Some(Head {
            planes,
            piece,
            dot: [word(4)?, word(5)?],
            width,
            height,
            is_grey: len >= 9 && !has_colors && word(8) == Some(1),
            colors,
            rows,
        })
    }

    /// What each number is that the planes make, the first of them its lowest bit.
    fn palette(&self) -> Vec<Dot> {
        let count = 1_usize << self.planes;
        let grey = |number: usize| {
            // The first plane is the darkest, and all of them are black.
            let ink = (number as u32).reverse_bits() >> (32 - self.planes);
            let light = 255 - (ink as usize * 255 / (count - 1)) as u8;
            [light, light, light, 255]
        };
        match &self.colors {
            Some(colors) => (0..count).map(|number| colors.get(number).copied().unwrap_or(BLACK)).collect(),
            None if self.is_grey || self.planes > 4 => (0..count).map(grey).collect(),
            None => {
                (0..count).map(|number| patterns::pen(patterns::pen_in_planes(number, self.planes))).collect()
            }
        }
    }
}

/// Draws one.
pub(crate) fn draw(data: &[u8], out: &mut Drawing) -> Result<(), Error> {
    let head = Head::read(data).ok_or(Error::NotThisFormat)?;
    out.frame = Rect::of([0.0; 2], [head.width as f64, head.height as f64]);
    out.per_inch = Some(head.dot.map(|dot| {
        let per_inch = 25_400.0 / f64::from(dot.max(1));
        // Many say 0 or 1. Then they are dots of a screen.
        if (10.0..=10_000.0).contains(&per_inch) { per_inch } else { 96.0 }
    }));
    let (image, is_whole) = head.image(&mut out.budget)?;
    if !is_whole {
        out.damage();
    }
    out.image(image, Matrix::SAME, Blend::Over)
}

impl Head<'_> {
    /// The bitmap, white where the file ends early, and whether it does not.
    fn image(&self, budget: &mut Budget) -> Result<(Image, bool), Error> {
        let (width, height) = (self.width, self.height);
        let mut image = if self.planes <= 8 {
            Image::few(width, height, self.palette(), budget)?
        } else {
            let mut image = Image::full(width, height, budget)?;
            image.map(|_| WHITE);
            image
        };
        let row_len = width.div_ceil(8);
        budget.memory(self.planes * row_len)?;
        let mut planes = vec![0; self.planes * row_len];
        let mut bytes = Bytes::new(self.rows);
        let mut y = 0;
        while y < height {
            // Four bytes before a row say how many times it is there.
            let times = match bytes.rest() {
                [0, 0, 0xff, times, ..] => {
                    bytes.at += 4;
                    usize::from(*times).max(1)
                }
                _ => 1,
            };
            budget.work(planes.len())?;
            for row in planes.chunks_mut(row_len) {
                if self.unpack(&mut bytes, row).is_none() {
                    return Ok((image, false));
                }
            }
            let bits = |x: usize| {
                let bytes = planes.iter().skip(x / 8).step_by(row_len);
                bytes
                    .enumerate()
                    .fold(0_u32, |bits, (plane, byte)| bits | u32::from(byte >> (7 - x % 8) & 1) << plane)
            };
            budget.work(width * self.planes)?;
            let (from, times) = (y * width, times.min(height - y));
            match &mut image.dots {
                Dots::Few(numbers, _) => {
                    let row = &mut numbers[from..][..width];
                    row.iter_mut().enumerate().for_each(|(x, number)| *number = bits(x) as u8);
                    (1..times).for_each(|more| numbers.copy_within(from..from + width, from + more * width));
                }
                Dots::Full(dots) => {
                    let row = &mut dots[from..][..width];
                    row.iter_mut().enumerate().for_each(|(x, dot)| *dot = self.color(bits(x)));
                    (1..times).for_each(|more| dots.copy_within(from..from + width, from + more * width));
                }
                Dots::Jpeg(_) => {}
            }
            y += times;
        }
        Ok((image, true))
    }

    /// Red, green and blue of a dot that says them itself, in 16 planes or more: first those of red, and of each the lowest bit.
    fn color(&self, bits: u32) -> Dot {
        if self.planes > 16 {
            let [red, green, blue, _] = bits.to_le_bytes();
            return [red, green, blue, 255];
        }
        let part = |from: u32, bits_of: u32| {
            let most = (1 << bits_of) - 1;
            ((bits >> from & most) * 255 / most) as u8
        };
        [part(0, 5), part(5, 6), part(11, 5), 255]
    }

    /// One row of one plane. None if the file ends before it does. A run that goes on beyond it is cut off.
    fn unpack(&self, bytes: &mut Bytes<'_>, row: &mut [u8]) -> Option<()> {
        let mut at = 0;
        while at < row.len() {
            let code = bytes.byte()?;
            let rest = &mut row[at..];
            at += match code {
                0 => {
                    let times = usize::from(bytes.byte()?);
                    let piece = bytes.take(self.piece)?;
                    let len = times * self.piece;
                    rest.iter_mut().zip(piece.iter().cycle().take(len)).for_each(|(to, &from)| *to = from);
                    len
                }
                0x80 => {
                    let len = usize::from(bytes.byte()?);
                    let plain = bytes.take(len)?;
                    rest.iter_mut().zip(plain).for_each(|(to, &from)| *to = from);
                    len
                }
                _ => {
                    let len = usize::from(code & 0x7f);
                    rest.iter_mut().take(len).for_each(|to| *to = if code & 0x80 == 0 { 0 } else { 0xff });
                    len
                }
            };
        }
        Some(())
    }
}
