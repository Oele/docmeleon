//! Bitmaps in a metafile.

use std::rc::Rc;

use docmeleon_core::{Error, How};
use docmeleon_packing::bitmap::Bitmap;

use super::{Brush, Reader, numbers};
use crate::bytes::Bytes;
use crate::dib::{self, Dib};
use crate::draw::Blend;
use crate::image::{BLACK, CLEAR, Dot, Image, WHITE};
use crate::shape::{Matrix, Rect};

/// How a bitmap goes over what is there: the names are those of the ways that Windows has a name for.
const COPY: u32 = 0xcc;
const COPY_TURNED: u32 = 0x33;
const AND: u32 = 0x88;
const PAINT: u32 = 0xee;
const INVERT: u32 = 0x66;

impl Reader<'_> {
    pub(super) fn bitmap(&mut self, code: u16, record: &[u8]) -> Result<Option<()>, Error> {
        let mut bytes = Bytes::new(record);
        // Without a bitmap a record is as long as its code says, and one word longer than it would be.
        let is_bare = record.len() == 2 * usize::from(code >> 8);
        let mut take = || {
            let mut operation = 0xcc_0020;
            let mut by_number = 0;
            if code != 0x0d33 {
                operation = bytes.little_long()?;
            }
            if matches!(code, 0x0f43 | 0x0d33) {
                by_number = bytes.little()?;
            }
            let (from, to);
            match code {
                0x0922 | 0x0940 => {
                    let [y, x] = numbers(&mut bytes)?;
                    if is_bare {
                        bytes.little()?;
                    }
                    let [high, wide, to_y, to_x] = numbers(&mut bytes)?;
                    (from, to) = ([x, y, wide, high], [to_x, to_y, wide, high]);
                }
                0x0d33 => {
                    bytes.take(4)?;
                    let [y, x, high, wide, to_y, to_x] = numbers(&mut bytes)?;
                    (from, to) = ([x, y, wide, high], [to_x, to_y, wide, high]);
                }
                _ => {
                    let [high, wide, y, x] = numbers(&mut bytes)?;
                    if is_bare && code != 0x0f43 {
                        bytes.little()?;
                    }
                    let [to_high, to_wide, to_y, to_x] = numbers(&mut bytes)?;
                    (from, to) = ([x, y, wide, high], [to_x, to_y, to_wide, to_high]);
                }
            }
            Some((operation, by_number, from, to))
        };
        let Some((operation, by_number, from, to)) = take() else { return Ok(None) };
        let [x, y, wide, high] = to;
        let operation = operation >> 16 & 0xff;
        // Where the lower four bits are as the upper four the bitmap does not matter.
        if (operation >> 2 & 0x33) == (operation & 0x33) {
            self.pattern(self.rect([x, y, x + wide, y + high]), operation << 16)?;
            return Ok(Some(()));
        }
        if is_bare {
            // It takes a part of the screen.
            self.out.lose(How::Dropped);
            return Ok(Some(()));
        }
        let data = bytes.rest();
        let dib = if matches!(code, 0x0922 | 0x0b23) {
            self.for_screen(data, data.get(10..).unwrap_or_default())?.map(|(mut image, is_two)| {
                if is_two {
                    let (fore, back) = (self.state.fore, self.state.back);
                    image.map(|dot| if dot == BLACK { fore } else { back });
                }
                Dib { image, is_from_below: false }
            })
        } else {
            let palette = self.state.palette.clone();
            dib::read(data, (by_number == 1).then_some(&palette[..]), &mut self.out.budget)?
        };
        let Some(Dib { image, is_from_below }) = dib else {
            self.out.lose(How::Dropped);
            return Ok(Some(()));
        };
        // Only these two count from below.
        let is_from_below = is_from_below && matches!(code, 0x0f43 | 0x0d33);
        self.blit(image, is_from_below, from, to, operation)?;
        Ok(Some(()))
    }

    /// Puts the part `from` of a bitmap at `to`: left, top, width and height, of which the last two may be less than nothing.
    fn blit(
        &mut self,
        image: Image,
        is_from_below: bool,
        from: [f64; 4],
        to: [f64; 4],
        operation: u32,
    ) -> Result<(), Error> {
        let [mut x, mut y, wide, high] = from;
        if is_from_below {
            y = image.height as f64 - y - high;
        }
        if wide == 0.0 || high == 0.0 || to[2] == 0.0 || to[3] == 0.0 {
            return Ok(());
        }
        let whole = Rect::of([0.0; 2], [image.width as f64, image.height as f64]);
        let source = Rect::of([x, y], [x + wide, y + high]);
        let part = source.within(whole);
        if part.is_empty() {
            return Ok(());
        }
        let mut image = if part == whole {
            image
        } else {
            let start = [part.left as usize, part.top as usize];
            (x, y) = (x - part.left, y - part.top);
            image.part(start, [part.width() as usize, part.height() as usize], &mut self.out.budget)?
        };
        let (across, down) = (to[2] / wide, to[3] / high);
        let matrix =
            Matrix([across, 0.0, 0.0, down, to[0] - x * across, to[1] - y * down]).then(self.matrix());
        let size = [image.width, image.height];
        let place = {
            let corner = matrix.at([size[0] as f64, size[1] as f64]);
            Rect::of(matrix.at([0.0; 2]), corner)
        };
        let blend = match operation {
            COPY => Blend::Over,
            COPY_TURNED => {
                image.map(|[r, g, b, a]| [!r, !g, !b, a]);
                Blend::Over
            }
            AND => Blend::Darken,
            // After a mask in the same place that is what stands in its hole.
            PAINT | INVERT => match self.out.take_mask(size, place) {
                Some(mask) => {
                    image = masked(image, &mask, &mut self.out.budget)?;
                    Blend::Over
                }
                None if operation == INVERT => Blend::Invert,
                None => {
                    if !image.all(|dot| dot == BLACK || dot == WHITE) {
                        self.out.lose(How::Approximated);
                    }
                    image.map(|dot| if dot == BLACK { CLEAR } else { dot });
                    Blend::Over
                }
            },
            _ => {
                self.out.lose(How::Approximated);
                Blend::Over
            }
        };
        self.out.image(image, matrix, blend)
    }

    /// A bitmap for one kind of screen: its head, and its rows. The second is whether it has only two colours, which are those of text.
    fn for_screen(&mut self, head: &[u8], rows: &[u8]) -> Result<Option<(Image, bool)>, Error> {
        let mut fourteen = [0; 14];
        let len = head.len().min(14);
        fourteen[..len].copy_from_slice(&head[..len]);
        let Some(bitmap) = Bitmap::of(&fourteen, rows) else { return Ok(None) };
        self.out.budget.memory(bitmap.dib_len())?;
        let is_two = (bitmap.planes, bitmap.bits) == (1, 1);
        Ok(dib::read(&bitmap.to_dib(), None, &mut self.out.budget)?.map(|dib| (dib.image, is_two)))
    }

    /// A brush that is a bitmap.
    pub(super) fn pattern_brush(&mut self, code: u16, record: &[u8]) -> Result<Option<Brush>, Error> {
        if code == 0x01f9 {
            let Some(rows) = record.get(32..) else { return Ok(None) };
            let image = self.for_screen(record, rows)?;
            return Ok(image.map(|(image, is_two)| Brush::Image(Rc::new(image), is_two)));
        }
        let mut bytes = Bytes::new(record);
        let (Some(style), Some(by_number)) = (bytes.little(), bytes.little()) else { return Ok(None) };
        if style == 3 {
            // One for a screen after all.
            let data = bytes.rest();
            let image = self.for_screen(data, data.get(10..).unwrap_or_default())?;
            return Ok(image.map(|(image, is_two)| Brush::Image(Rc::new(image), is_two)));
        }
        let palette = self.state.palette.clone();
        let palette = (by_number == 1).then_some(&palette[..]);
        let dib = dib::read(bytes.rest(), palette, &mut self.out.budget)?;
        Ok(dib.map(|dib| Brush::Image(Rc::new(dib.image), false)))
    }
}

/// A bitmap with holes where its mask is white and it is black.
fn masked(image: Image, mask: &Image, budget: &mut docmeleon_core::Budget) -> Result<Image, Error> {
    let (width, height) = (image.width, image.height);
    let mut out = Image::full(width, height, budget)?;
    if let crate::image::Dots::Full(dots) = &mut out.dots {
        for (at, dot) in dots.iter_mut().enumerate() {
            let (x, y) = (at % width, at / width);
            let own: Dot = image.dot(x, y);
            let is_hole = own == BLACK && matches!(mask.dot(x, y), WHITE | CLEAR);
            *dot = if is_hole { CLEAR } else { own };
        }
    }
    Ok(out.fewer())
}
