//! The pictures of a file. Most of them are not in it: only the name of their own file is.

use std::collections::HashMap;

use docmeleon_core::{Budget, Error, How, Length, What};
use docmeleon_text::{Picture, PictureId, PictureKind, PlacedPicture, Sides};

use crate::file::{Blocks, UNICODE, number};
use crate::objects::Object;
use crate::read::Reader;
use crate::tokens::short_name;

/// What is before the first picture, and before the bytes of each one.
const START: usize = 16;
const HEAD: usize = 120;
/// Where before them is how wide and high it is, in dots.
const SIZE: usize = 98;
/// The same in old files. The first picture there is none, but a pattern for others.
const OLD_START: usize = 0;
const OLD_HEAD: usize = 76;
const OLDEST_HEAD: usize = 67;

/// A picture in the file, or the name of one.
#[derive(Clone, Copy, Debug)]
struct Stored<'a> {
    data: &'a [u8],
    /// How wide and high it is, in dots.
    size: [u32; 2],
}

/// All pictures of a file, and those that already are in the document.
#[derive(Default)]
pub(crate) struct Pictures<'a> {
    stored: Vec<Stored<'a>>,
    placed: HashMap<usize, Option<PictureId>>,
}

impl<'a> Pictures<'a> {
    pub(crate) fn of(blocks: &Blocks<'a>, budget: &mut Budget) -> Result<Pictures<'a>, Error> {
        let mut pictures = Pictures::default();
        let Some(block) = blocks.get(b"DPIC") else { return Ok(pictures) };
        let data = block.data;
        let (start, head) = match blocks.version {
            UNICODE.. => (START, HEAD),
            3000.. => (OLD_START, OLD_HEAD),
            _ => (OLD_START, OLDEST_HEAD),
        };
        let count = blocks.order.word(data, start);
        let mut at = start + 2;
        if start == OLD_START {
            let Some(len) = number(data, &mut at) else { return Ok(pictures) };
            at = at.saturating_add(len as usize);
        }
        for _ in 1..count {
            let Some(len) = number(data, &mut at) else { break };
            let end = at.saturating_add(len as usize);
            let Some(entry) = data.get(at..end).filter(|entry| entry.len() >= head) else { break };
            at = end;
            if short_name(data, &mut at, blocks.version < UNICODE).is_none() {
                break;
            }
            budget.memory(size_of::<Stored<'_>>())?;
            let side = |place: usize| blocks.order.long(entry, place);
            let bytes = &entry[head..];
            // Old files do not say it so plainly, but the picture itself does.
            let own = |place: usize| u32::from(crate::file::Order::Big.word(bytes, place));
            let size = if head == HEAD { [side(SIZE), side(SIZE + 4)] } else { [own(12), own(14)] };
            pictures.stored.push(Stored { data: bytes, size });
        }
        Ok(pictures)
    }
}

impl Reader<'_> {
    /// The picture that an object shows; none if it is not in the file or of a kind that nobody else knows.
    pub(crate) fn picture(&mut self, object: &Object<'_>) -> Result<Option<PlacedPicture>, Error> {
        let (number, [x, y, wide, high]) = object.picture(self.blocks);
        let index = usize::from(number).wrapping_sub(1);
        let id = match self.pictures.placed.get(&index) {
            Some(id) => *id,
            None => {
                let id = self.store(index)?;
                self.pictures.placed.insert(index, id);
                id
            }
        };
        let (Some(id), Some(stored)) = (id, self.pictures.stored.get(index)) else {
            self.lose(What::Picture, How::Dropped, object.place);
            return Ok(None);
        };
        let [width, height] = [object.right - object.left, object.bottom - object.top];
        if width <= Length::ZERO || height <= Length::ZERO {
            return Ok(Some(PlacedPicture::new(id)));
        }
        // It shows a part, from one dot to another, as large as the object is. Of the whole the last dot is one less than the width.
        let cut = |from: u32, len: u32, all: u32, shown: Length| {
            let len = i64::from(len) + 1;
            let (from, all) = (i64::from(from), i64::from(all));
            let is_part = len > 1 && all > 0 && from + len <= all;
            let scaled = |dots: i64| shown.scaled(dots, len);
            if is_part {
                [scaled(from), scaled(all - from - len), scaled(all)]
            } else {
                [Length::ZERO, Length::ZERO, shown]
            }
        };
        let [left, right, _] = cut(x, wide, stored.size[0], width);
        let [top, bottom, _] = cut(y, high, stored.size[1], height);
        Ok(Some(PlacedPicture {
            width: Some(width),
            height: Some(height),
            crop: Sides { top, right, bottom, left },
            ..PlacedPicture::new(id)
        }))
    }

    /// Puts a picture into the document.
    fn store(&mut self, index: usize) -> Result<Option<PictureId>, Error> {
        let Some(Stored { data, .. }) = self.pictures.stored.get(index).copied() else { return Ok(None) };
        let (kind, data) = if let Some(image) = Image::of(data) {
            self.budget.memory(image.dib_len())?;
            self.budget.work(image.dib_len())?;
            let Some(data) = image.to_dib() else { return Ok(None) };
            (PictureKind::Dib, data)
        } else {
            let Some((kind, data)) = PictureKind::in_file(data, "") else { return Ok(None) };
            self.budget.memory(data.len())?;
            (kind, data.to_vec())
        };
        let id = PictureId(self.document.pictures.len() as u32);
        self.document.pictures.push(Picture { kind, data: data.into() });
        Ok(Some(id))
    }
}

/// A bitmap of GEM, the system of the Atari: a header, and rows that are packed.
struct Image<'a> {
    pattern: usize,
    /// How large a dot is, in thousandths of a millimetre.
    dot: [u16; 2],
    width: u16,
    height: u16,
    rows: &'a [u8],
}

impl<'a> Image<'a> {
    /// Takes a picture that begins as one of GEM with black and white dots.
    fn of(data: &'a [u8]) -> Option<Image<'a>> {
        let head: &[u8; 16] = data.first_chunk()?;
        let word = |at: usize| u16::from_be_bytes([head[2 * at], head[2 * at + 1]]);
        let is_known =
            word(0) == 1 && (8..=64).contains(&word(1)) && word(2) == 1 && (1..=8).contains(&word(3));
        let rows = data.get(2 * usize::from(word(1))..)?;
        let image =
            Image { pattern: word(3).into(), dot: [word(4), word(5)], width: word(6), height: word(7), rows };
        (is_known && image.width > 0 && image.height > 0).then_some(image)
    }

    fn row_len(&self) -> usize {
        usize::from(self.width).div_ceil(8)
    }

    /// How long the bitmap for Windows is.
    fn dib_len(&self) -> usize {
        48 + self.row_len().next_multiple_of(4) * usize::from(self.height)
    }

    /// The same picture as a bitmap for Windows: a header, two colours, and the rows from the last one on. What is missing is white.
    fn to_dib(&self) -> Option<Vec<u8>> {
        let row_len = self.row_len();
        let line = row_len.next_multiple_of(4);
        let mut out = Vec::with_capacity(self.dib_len());
        for number in [40, self.width.into(), self.height.into(), 1 | 1 << 16, 0, 0] {
            out.extend(u32::to_le_bytes(number));
        }
        for dot in self.dot {
            out.extend(1_000_000u32.checked_div(dot.into()).unwrap_or(0).to_le_bytes());
        }
        out.extend([0; 8]);
        out.extend([255, 255, 255, 0, 0, 0, 0, 0]);
        let start = out.len();
        out.resize(start + line * usize::from(self.height), 0);
        let mut at = 0;
        let mut rows = usize::from(self.height);
        let mut row = Vec::with_capacity(row_len + 0x100 * 8);
        while rows > 0 {
            // Three bytes say that the next row is there more than once.
            let mut times = 1;
            if self.rows.get(at..at + 3) == Some(&[0, 0, 0xff]) {
                times = usize::from(*self.rows.get(at + 3)?).max(1);
                at += 4;
            }
            row.clear();
            while row.len() < row_len {
                let Some(&byte) = self.rows.get(at) else {
                    return (rows < usize::from(self.height)).then_some(out);
                };
                let count = usize::from(self.rows.get(at + 1).copied().unwrap_or(0));
                let from = |len: usize| self.rows.get(at + 2..at + 2 + len).unwrap_or_default();
                match byte {
                    0 => {
                        (0..count).for_each(|_| row.extend(from(self.pattern)));
                        at += 2 + self.pattern;
                    }
                    0x80 => {
                        row.extend(from(count));
                        at += 2 + count;
                    }
                    _ => {
                        let dots = if byte & 0x80 == 0 { 0 } else { 0xff };
                        row.resize(row.len() + usize::from(byte & 0x7f), dots);
                        at += 1;
                    }
                }
            }
            for _ in 0..times.min(rows) {
                rows -= 1;
                out[start + line * rows..][..row_len].copy_from_slice(&row[..row_len]);
            }
        }
        Some(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_picture_of_gem() {
        let head = [1, 8, 1, 2, 372, 372, 20, 5].map(u16::to_be_bytes).concat();
        let rows = [
            // A row with white, black and bytes as they are, one that is there twice, and one of a pattern.
            &[0x01, 0x81, 0x80, 1, 0xf0][..],
            &[0, 0, 0xff, 2, 0x83],
            &[0, 2, 0xaa, 0x55],
            &[0x03],
        ];
        let file = [head, rows.concat()].concat();
        let image = Image::of(&file).expect("a picture");
        let dib = image.to_dib().expect("a bitmap");
        assert_eq!(dib.len(), image.dib_len());
        assert_eq!(dib[24..28], 2688u32.to_le_bytes());
        let rows: Vec<&[u8]> = dib[48..].chunks(4).map(|row| &row[..3]).collect();
        assert_eq!(rows, [[0; 3], [0xaa, 0x55, 0xaa], [0xff; 3], [0xff; 3], [0, 0xff, 0xf0]]);
        assert!(Image::of(b"\x89PNG\r\n\x1a\n--------").is_none());
        // Nothing but a header is no picture, and one that ends early is white from there on.
        assert!(Image::of(&file[..16]).expect("a picture").to_dib().is_none());
        assert!(Image::of(&file[..25]).expect("a picture").to_dib().is_some());
    }
}
