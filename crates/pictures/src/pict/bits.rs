//! Bitmaps in a picture, and QuickTime's photographs.

use std::rc::Rc;

use docmeleon_core::{Error, How};

use super::{Pattern, Read, Reader, color, pattern, rect, region};
use crate::bytes::Bytes;
use crate::draw::Blend;
use crate::image::{BLACK, CLEAR, Dot, Dots, Image, WHITE};
use crate::shape::{Matrix, Path, Rect};

/// What stands before the rows of a bitmap.
#[derive(Clone, Copy, Debug)]
struct Head {
    row_len: usize,
    bounds: Rect,
    depth: u16,
    packing: u16,
    /// Whether it says more than the two above: then it may have a table of colours.
    is_map: bool,
}

impl Head {
    fn read(bytes: &mut Bytes<'_>, is_direct: bool) -> Option<Head> {
        let word = bytes.big()?;
        let bounds = rect(bytes)?;
        let is_map = word & 0x8000 != 0 || is_direct;
        let mut head = Head { row_len: usize::from(word & 0x3fff), bounds, depth: 1, packing: 0, is_map };
        if is_map {
            bytes.big()?; // the version
            head.packing = bytes.big()?;
            bytes.take(4 + 8 + 2)?; // the packed length, the resolution and the kind of dots
            head.depth = bytes.big()?;
            bytes.take(2 + 2 + 4 + 4 + 4)?; // the parts of a dot and their length, planes, the table, nothing
        }
        Some(head)
    }

    fn size(&self) -> [usize; 2] {
        [self.bounds.width() as usize, self.bounds.height() as usize]
    }

    /// One row, unpacked: about `most` bytes of it.
    fn row(&self, bytes: &mut Bytes<'_>, is_packed: bool, most: usize) -> Option<Vec<u8>> {
        let (depth, packing) = (self.depth, self.packing);
        if self.row_len < 8 || !is_packed || (depth >= 16 && packing == 1) {
            return bytes.take(self.row_len).map(<[u8]>::to_vec);
        }
        if depth == 32 && packing == 2 {
            return bytes.take(self.row_len / 4 * 3).map(<[u8]>::to_vec);
        }
        let len = if self.row_len > 250 { usize::from(bytes.big()?) } else { usize::from(bytes.byte()?) };
        let mut data = Bytes::new(bytes.take(len)?);
        // Dots of sixteen bits are packed as whole words.
        let unit = if depth == 16 { 2 } else { 1 };
        let mut out = Vec::with_capacity(self.row_len.min(most));
        while let Some(n) = data.byte().filter(|_| out.len() < most) {
            match n {
                0..0x80 => match data.take((usize::from(n) + 1) * unit) {
                    Some(some) => out.extend(some),
                    None => break,
                },
                0x80 => {}
                _ => match data.take(unit) {
                    Some(one) => (0..257 - usize::from(n)).for_each(|_| out.extend(one)),
                    None => break,
                },
            }
        }
        Some(out)
    }

    /// The dots, with a number for each where there are colours by number: `colors` are those.
    fn image(
        &self,
        bytes: &mut Bytes<'_>,
        is_packed: bool,
        colors: Vec<Dot>,
        reader: &mut Reader<'_>,
    ) -> Result<Option<Image>, Error> {
        let [width, height] = self.size();
        let depth = usize::from(self.depth);
        if !matches!(depth, 1 | 2 | 4 | 8 | 16 | 32) {
            return Ok(None);
        }
        let budget = &mut reader.out.budget;
        let mut image = if depth <= 8 {
            Image::few(width, height, colors, budget)?
        } else {
            Image::full(width, height, budget)?
        };
        let is_planar = depth == 32 && self.packing == 4 && self.row_len >= 8 && is_packed;
        let is_three = depth == 32 && self.packing == 2 && self.row_len >= 8 && is_packed;
        for y in 0..height {
            let Some(row) = self.row(bytes, is_packed, 4 * width + 4) else {
                reader.out.damage();
                break;
            };
            reader.out.budget.work(row.len() + 1)?;
            match &mut image.dots {
                Dots::Few(numbers, _) => {
                    let mask = ((1_u16 << depth) - 1) as u8;
                    for (x, number) in numbers[y * width..][..width].iter_mut().enumerate() {
                        let byte = row.get(x * depth / 8).copied().unwrap_or(0);
                        *number = byte >> (8 - depth - x * depth % 8) & mask;
                    }
                }
                Dots::Full(dots) => {
                    for (x, dot) in dots[y * width..][..width].iter_mut().enumerate() {
                        let of = |at: usize| row.get(at).copied();
                        let three = if depth == 16 {
                            let n = of(2 * x).zip(of(2 * x + 1)).map(|(a, b)| u16::from_be_bytes([a, b]));
                            let five = |n: u16| ((n & 31) * 255 / 31) as u8;
                            n.map(|n| [five(n >> 10), five(n >> 5), five(n)])
                        } else {
                            let (at, apart) = if is_planar {
                                // The planes one after the other: a fourth, for what shines through, comes first.
                                ((row.len() / width).saturating_sub(3) * width + x, width)
                            } else if is_three {
                                (3 * x, 1)
                            } else {
                                (4 * x + 1, 1)
                            };
                            let three = (of(at), of(at + apart), of(at + 2 * apart));
                            if let (Some(r), Some(g), Some(b)) = three { Some([r, g, b]) } else { None }
                        };
                        if let Some([r, g, b]) = three {
                            *dot = [r, g, b, 255];
                        }
                    }
                }
                Dots::Jpeg(_) => {}
            }
        }
        Ok(Some(image))
    }
}

/// A table of colours: 256, of which those that are not there are black.
fn colors(bytes: &mut Bytes<'_>) -> Option<Vec<Dot>> {
    bytes.big_long()?;
    let flags = bytes.big()?;
    let mut colors = vec![BLACK; 256];
    for at in 0..=bytes.big()? {
        let (number, color) = (bytes.big()?, color(bytes)?);
        // The table of a screen is in order, and its numbers say nothing.
        let number = if flags & 0x8000 != 0 { at } else { number };
        if let Some(place) = colors.get_mut(usize::from(number)) {
            *place = color;
        }
    }
    Some(colors)
}

impl Reader<'_> {
    pub(super) fn bits(&mut self, bytes: &mut Bytes<'_>, code: u16) -> Read {
        let photograph = self.photograph.take();
        let (is_packed, is_masked, is_direct) = (code & 8 != 0, code & 1 != 0, code & 2 != 0);
        let mut before = || {
            if is_direct {
                bytes.big_long()?; // where the dots were in memory
            }
            let head = Head::read(bytes, is_direct)?;
            let colors = if head.is_map && !is_direct { Some(colors(bytes)?) } else { None };
            let (from, to, mode) = (rect(bytes)?, rect(bytes)?, bytes.big()?);
            let mask = if is_masked { Some(region(bytes)?) } else { None };
            Some((head, colors, from, to, mode, mask))
        };
        let Some((head, colors, from, to, mode, mask)) = before() else { return Ok(None) };
        let is_colored = colors.is_some() || is_direct;
        let (table, blend) = match colors {
            Some(mut colors) => {
                colors.truncate(1 << head.depth.min(8));
                (colors, Blend::Over)
            }
            None => self.two(mode),
        };
        let Some(mut image) = head.image(bytes, is_packed, table, self)? else { return Ok(None) };
        // For a Mac without QuickTime a picture may have a sign in the photograph's place.
        if photograph == Some(to) && !head.is_map {
            return Ok(Some(()));
        }
        if is_colored {
            self.color_mode(&mut image, mode);
        }
        self.place(image, head.bounds, from, to, mask, blend)?;
        Ok(Some(()))
    }

    /// What white and black dots become in one of QuickDraw's ways of drawing.
    fn two(&mut self, mode: u16) -> (Vec<Dot>, Blend) {
        let (fore, back) = (self.fore, self.back);
        let mode = match mode {
            0..32 => mode & 7,
            64 => 0,
            36 => 1,
            _ => {
                self.out.lose(How::Approximated);
                1
            }
        };
        let (mut two, blend) = match mode & 3 {
            0 => ([back, fore], Blend::Over),
            1 => ([CLEAR, fore], Blend::Over),
            2 => ([CLEAR, WHITE], Blend::Invert),
            _ => ([CLEAR, back], Blend::Over),
        };
        if mode & 4 != 0 {
            two.reverse();
        }
        (two.to_vec(), blend)
    }

    /// The same for one with colours of its own.
    fn color_mode(&mut self, image: &mut Image, mode: u16) {
        let is_two = image.all(|dot| dot == BLACK || dot == WHITE);
        match mode {
            0 | 64 => {}
            1 | 36 => {
                let clear = if mode == 36 { self.back } else { WHITE };
                image.map(|dot| if dot == clear { CLEAR } else { dot });
            }
            3 if is_two => {
                let back = self.back;
                image.map(|dot| if dot == WHITE { CLEAR } else { back });
            }
            4 => image.map(|[r, g, b, a]| [!r, !g, !b, a]),
            _ => self.out.lose(How::Approximated),
        }
    }

    /// Puts the part `from` of an image at `to`.
    fn place(
        &mut self,
        image: Image,
        bounds: Rect,
        from: Rect,
        to: Rect,
        mask: Option<Path>,
        blend: Blend,
    ) -> Result<(), Error> {
        if from.is_empty() || to.is_empty() {
            return Ok(());
        }
        let matrix = Matrix::fitting(from, to);
        let shown = from.within(bounds);
        if shown.is_empty() {
            return Ok(());
        }
        let is_all = shown == bounds;
        let is_jpeg = matches!(image.dots, Dots::Jpeg(_));
        let (image, start) = if is_all || is_jpeg {
            (image, [bounds.left, bounds.top])
        } else {
            let start = [shown.left - bounds.left, shown.top - bounds.top].map(|n| n as usize);
            let size = [shown.width() as usize, shown.height() as usize];
            (image.part(start, size, &mut self.out.budget)?, [shown.left, shown.top])
        };
        let moved = self.moved();
        let clip = self.out.clip().clone();
        let mut inside = clip.clone();
        if is_jpeg && !is_all {
            inside.and_rect(Rect::around(to.corners().map(|corner| moved.at(corner))).unwrap_or(to));
        }
        if let Some(mask) = mask {
            inside.paths.push(Rc::new(mask.through(&moved)));
        }
        self.out.set_clip(inside);
        self.out.image(image, Matrix::moving(start[0], start[1]).then(matrix).then(moved), blend)?;
        self.out.set_clip(clip);
        Ok(())
    }

    /// A pattern of colours: one of a single colour (type 2), or a bitmap, with one in black and white for old Macintoshes.
    pub(super) fn colored_pattern(&mut self, bytes: &mut Bytes<'_>) -> Option<Pattern> {
        let kind = bytes.big()?;
        let bits = pattern(bytes)?;
        if kind == 2 {
            return color(bytes).map(Pattern::Color);
        }
        if kind == 0 {
            return Some(Pattern::Bits(bits));
        }
        let head = Head::read(bytes, true)?;
        let colors = colors(bytes)?;
        match head.image(bytes, true, colors, self) {
            Ok(Some(image)) if image.width > 0 && image.height > 0 => Some(Pattern::Image(Rc::new(image))),
            Ok(_) => Some(Pattern::Bits(bits)),
            // Too large to be one.
            Err(_) => None,
        }
    }

    /// A photograph of QuickTime's: where it goes, and a JPEG file. After it comes what a Macintosh without QuickTime is to draw
    /// instead: a pen's size that is 174 high and as wide as what follows is long, words; or else a bitmap in the same place.
    pub(super) fn quicktime(&mut self, bytes: &mut Bytes<'_>) -> Read {
        let Some(data) = bytes.big_long().and_then(|len| bytes.take(len as usize)) else { return Ok(None) };
        let Some(photo) = Photograph::read(data) else {
            // Another way to pack it. What comes instead shows.
            self.out.lose(How::Replaced);
            return Ok(Some(()));
        };
        let [width, height] = photo.size;
        self.out.budget.memory(photo.data.len())?;
        let image = Image { width, height, dots: Dots::Jpeg(photo.data.to_vec()) };
        let bounds = Rect::of([0.0; 2], [width as f64, height as f64]);
        let whole = Rect { right: photo.from.right, bottom: photo.from.bottom, ..photo.from };
        self.place(image, bounds, whole, photo.to, photo.mask, Blend::Over)?;
        self.photograph = Some(photo.to);
        let next = bytes.at.next_multiple_of(2);
        if let Some(&[0, 7, 0, 174, high, low]) = bytes.data.get(next..next + 6) {
            let after = next + 6 + usize::from(u16::from_be_bytes([high, low]));
            if after <= bytes.data.len() {
                bytes.at = after;
            }
        }
        Ok(Some(()))
    }
}

struct Photograph<'a> {
    from: Rect,
    to: Rect,
    mask: Option<Path>,
    size: [usize; 2],
    data: &'a [u8],
}

impl<'a> Photograph<'a> {
    /// None if it is no JPEG.
    fn read(data: &'a [u8]) -> Option<Photograph<'a>> {
        let mut bytes = Bytes::new(data);
        bytes.big()?; // the version
        // Three rows of three.
        let mut matrix = [0.0; 9];
        for n in &mut matrix {
            *n = bytes.big_fixed()?;
        }
        let [across, b, _, c, down, _, x, y, _] = matrix;
        let matte = bytes.big_long()? as usize;
        rect(&mut bytes)?;
        bytes.big()?; // the way of drawing
        let from = rect(&mut bytes)?;
        bytes.big_long()?; // how exact it should be
        let mask = bytes.big_long()? as usize;
        if matte > 0 {
            // It has a description of its own, with its length first.
            let len = bytes.big_long()? as usize;
            bytes.take(len.checked_sub(4)?.checked_add(matte)?)?;
        }
        let mask = if mask > 0 { region(&mut Bytes::new(bytes.take(mask)?)) } else { None };
        let len = bytes.big_long()? as usize;
        let mut about = Bytes::new(bytes.take(len.checked_sub(4)?)?);
        let codec = about.take(4)?;
        about.take(24)?;
        let size = [usize::from(about.big()?), usize::from(about.big()?)];
        let data = bytes.rest();
        let is_straight = b == 0.0 && c == 0.0 && across > 0.0 && down > 0.0;
        if codec != b"jpeg" || !is_straight || size.contains(&0) || !data.starts_with(&[0xff, 0xd8]) {
            return None;
        }
        let to = Rect {
            left: from.left * across + x,
            top: from.top * down + y,
            right: from.right * across + x,
            bottom: from.bottom * down + y,
        };
        Some(Photograph { from, to, mask, size, data })
    }
}
