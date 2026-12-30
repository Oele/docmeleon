//! Pictures. The program keeps all of them as drawings of Micrografx, also those that came from elsewhere: a picture of Windows is
//! in such a drawing as a whole.

use std::collections::HashSet;

use docmeleon_core::{Budget, Error, How, Length, What};
use docmeleon_text::{Picture, PictureId, PictureKind, PlacedPicture};

use crate::file::{long, word};
use crate::frames::Frame;
use crate::read::Reader;
use crate::styles::FrameStyle;

/// The records of a drawing: one of its parts, a piece of a picture of Windows, and the last one.
const PART: u8 = 0x07;
const PIECE: u8 = 0x26;
const END: u8 = 0xfe;
/// The part that a picture of Windows is.
const METAFILE: u8 = 0x1e;
/// A length that says that the real one comes behind it.
const LONG: u8 = 0xff;
/// Before one of the same bytes, in data that is packed. The records with this number are not.
const RUN: u8 = 0xff;
const PLAIN: u8 = 0xff;
/// What a picture of Windows begins with.
const HEAD: &[u8] = &[1, 0, 9, 0, 0, 3];
const HEAD_LEN: usize = 18;

/// Where a part that is a picture of Windows says which piece of the plane the picture fills: where that begins, and how large
/// it is.
const WINDOW: usize = 0x2a;
const PART_LEN: usize = WINDOW + 8;
/// Where it says how large the part is in the drawing, and where it stands there.
const STAND: std::ops::Range<usize> = 10..20;
/// The records of a picture of Windows that say the same.
const SET_ORIGIN: u16 = 0x020b;
const SET_EXTENT: u16 = 0x020c;

/// A picture of Windows, and the part of the drawing that it is.
#[derive(Debug, Default, PartialEq, Eq)]
struct Metafile {
    part: Vec<u8>,
    data: Vec<u8>,
}

/// What is in a drawing.
#[derive(Debug, Default, PartialEq, Eq)]
struct Drawing {
    pictures: Vec<Metafile>,
    /// It has lines and the like of its own.
    has_more: bool,
    is_damaged: bool,
}

/// Goes through the records of a drawing.
fn drawing(data: &[u8], budget: &mut Budget) -> Result<Drawing, Error> {
    let mut out = Drawing::default();
    let mut at = 0;
    budget.work(data.len())?;
    loop {
        let mut len = match data.get(at) {
            Some(&LONG) => usize::from(word(data, at + 1)),
            Some(&len) => usize::from(len),
            None => break,
        };
        at += if data[at] == LONG { 3 } else { 1 };
        let Some(&kind) = data.get(at) else { break };
        at += 1;
        if kind == END {
            return Ok(out);
        }
        budget.work(len)?;
        let is_piece = kind == PIECE && !out.pictures.is_empty();
        if is_piece {
            budget.memory(len)?;
        }
        let mut part = Vec::new();
        while len > 0 {
            let Some(&byte) = data.get(at) else { break };
            let (byte, times, used) = match data.get(at + 1..at + 3) {
                _ if byte != RUN || kind == PLAIN => (byte, 1, 1),
                Some(&[times, byte]) => (byte, usize::from(times).min(len), 3),
                _ => break,
            };
            at += used;
            // One that is no byte at all is damage, but ends all the same.
            len -= times;
            let bytes = std::iter::repeat_n(byte, times);
            if let Some(picture) = out.pictures.last_mut().filter(|_| is_piece) {
                picture.data.extend(bytes);
            } else if kind == PART {
                part.extend(bytes.take(PART_LEN - part.len()));
            }
        }
        if len > 0 {
            break;
        }
        if part.first() == Some(&METAFILE) {
            budget.memory(size_of::<Metafile>() + PART_LEN)?;
            out.pictures.push(Metafile { part, data: Vec::new() });
        } else if kind == PART {
            out.has_more = true;
        }
    }
    out.is_damaged = true;
    Ok(out)
}

impl Metafile {
    /// The picture without what is behind it, if it is one. If only the drawing says which piece of the plane it fills, the
    /// picture says it itself from now on: nothing else would show it at the right size.
    fn into_data(self, budget: &mut Budget) -> Result<Option<Vec<u8>>, Error> {
        let mut data = self.data;
        let len = 2 * u64::from(long(&data, 6));
        if !data.starts_with(HEAD) || len < HEAD_LEN as u64 || len > data.len() as u64 {
            return Ok(None);
        }
        data.truncate(len as usize);
        let Some(&[x, x_high, y, y_high, wide, wide_high, high, high_high]) = self.part.get(WINDOW..PART_LEN)
        else {
            return Ok(Some(data));
        };
        let is_empty = [wide, wide_high] == [0; 2] || [high, high_high] == [0; 2];
        if is_empty || has_window(&data, budget)? {
            return Ok(Some(data));
        }
        // Each record says first how many words long it is, and has y before x.
        let mut records = Vec::new();
        for (kind, place) in
            [(SET_ORIGIN, [y, y_high, x, x_high]), (SET_EXTENT, [high, high_high, wide, wide_high])]
        {
            records.extend(5u32.to_le_bytes());
            records.extend(kind.to_le_bytes());
            records.extend(place);
        }
        budget.memory(records.len())?;
        let words = long(&data, 6) + records.len() as u32 / 2;
        data[6..10].copy_from_slice(&words.to_le_bytes());
        data.splice(HEAD_LEN..HEAD_LEN, records);
        Ok(Some(data))
    }
}

/// Whether a picture of Windows says itself which piece of the plane it fills.
fn has_window(data: &[u8], budget: &mut Budget) -> Result<bool, Error> {
    let mut at = HEAD_LEN;
    while let Some(record) = data.get(at..).filter(|rest| rest.len() >= 6) {
        budget.work(1)?;
        let words = long(record, 0) as usize;
        if word(record, 4) == SET_EXTENT {
            return Ok(true);
        }
        if words < 3 || words > record.len() / 2 {
            break;
        }
        at += 2 * words;
    }
    Ok(false)
}

impl Reader<'_> {
    /// What is in a frame with a picture.
    pub(crate) fn picture(&mut self, frame: &Frame, style: &FrameStyle) -> Result<Vec<PlacedPicture>, Error> {
        let group = self.groups.get(&frame.group).copied().unwrap_or_default();
        if frame.group == 0 || group.data_len == 0 {
            // A frame for a picture that never came.
            return Ok(Vec::new());
        }
        let drawing = drawing(group.data(), &mut self.budget)?;
        if drawing.is_damaged {
            self.lose(What::Damage, How::Dropped);
        }
        // Those that all stand at the same place fill the frame.
        let stands: HashSet<_> = drawing.pictures.iter().map(|one| one.part.get(STAND)).collect();
        let is_full = stands.len() == 1 && !drawing.has_more;
        let mut placed = Vec::new();
        for metafile in drawing.pictures {
            let Some(data) = metafile.into_data(&mut self.budget)? else {
                self.lose(What::Picture, How::Dropped);
                continue;
            };
            self.budget.memory(data.len() + size_of::<Picture>() + size_of::<PlacedPicture>())?;
            let id = PictureId(self.document.pictures.len() as u32);
            self.document.pictures.push(Picture { kind: PictureKind::Wmf, data: data.into() });
            let mut picture = PlacedPicture::new(id);
            let margins = style.margins;
            let size =
                [frame.width() - margins.left - margins.right, frame.height() - margins.top - margins.bottom];
            if is_full && size.iter().all(|&side| side > Length::ZERO) {
                (picture.width, picture.height) = (Some(size[0]), Some(size[1]));
            }
            placed.push(picture);
        }
        if drawing.has_more {
            self.lose(What::Picture, How::Dropped);
        }
        Ok(placed)
    }
}

#[cfg(test)]
mod tests {
    use docmeleon_core::Limits;

    use super::*;

    fn read(data: &[u8]) -> Drawing {
        drawing(data, &mut Budget::new(&Limits::default())).unwrap()
    }

    #[test]
    fn a_picture_in_pieces() {
        let start = b"\x01\xff\x02\x04\x03aaaa";
        let mut data = start.to_vec();
        data.extend(b"\x02\x07\x1e\0");
        data.extend(b"\x05\x26ab\xff\x03c");
        data.extend(b"\xff\x02\x00\x26de");
        data.extend(b"\0\xfe");
        let picture = Metafile { part: vec![METAFILE, 0], data: b"abcccde".to_vec() };
        let whole = Drawing { pictures: vec![picture], has_more: false, is_damaged: false };
        assert_eq!(read(&data), whole);
        data.truncate(data.len() - 3);
        assert!(read(&data).is_damaged);
    }

    #[test]
    fn a_drawing_without_one() {
        let expected = Drawing { pictures: Vec::new(), has_more: true, is_damaged: false };
        assert_eq!(read(b"\x02\x07\x02\0\0\xfe"), expected);
        assert_eq!(read(b"\0\xfe"), Drawing::default());
        // A run of nothing goes on.
        assert!(read(b"\x02\x26\xff\0\0").is_damaged);
    }

    /// A picture of Windows with these records, in a part that says this of its place.
    fn whole(window: &[u8], records: &[u8]) -> Option<Vec<u8>> {
        let mut data = HEAD.to_vec();
        data.extend(((HEAD_LEN + records.len()) as u32 / 2).to_le_bytes());
        data.resize(HEAD_LEN, 0);
        data.extend(records);
        data.extend(b"more");
        let mut part = vec![0; WINDOW];
        part.extend(window);
        Metafile { part, data }.into_data(&mut Budget::new(&Limits::default())).unwrap()
    }

    #[test]
    fn a_metafile_says_what_it_fills() {
        let data = whole(b"\x01\0\x02\0\x03\0\x04\0", b"\x03\0\0\0\0\0").unwrap();
        assert_eq!(long(&data, 6) as usize, data.len() / 2);
        let expected = b"\x05\0\0\0\x0b\x02\x02\0\x01\0\x05\0\0\0\x0c\x02\x04\0\x03\0\x03\0\0\0\0\0";
        assert_eq!(data[HEAD_LEN..], expected[..]);
        // One that says it itself, and a drawing that says nothing.
        let own = b"\x05\0\0\0\x0c\x02\x09\0\x09\0";
        assert_eq!(whole(b"\x01\0\x02\0\x03\0\x04\0", own).unwrap()[HEAD_LEN..], own[..]);
        assert_eq!(whole(&[0; 8], b"").unwrap().len(), HEAD_LEN);
        assert_eq!(whole(b"", b"").unwrap().len(), HEAD_LEN);
    }

    #[test]
    fn only_whole_metafiles() {
        let into = |data: &[u8]| {
            let metafile = Metafile { part: Vec::new(), data: data.to_vec() };
            metafile.into_data(&mut Budget::new(&Limits::default())).unwrap()
        };
        let mut data = HEAD.to_vec();
        data.extend(9u32.to_le_bytes());
        data.resize(20, 0);
        assert_eq!(into(&data).unwrap().len(), 18);
        assert_eq!(into(&data[..16]), None);
    }
}
