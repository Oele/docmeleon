//! Frames, which have a text, a table or a picture, and stand in the text or beside it.

use std::borrow::Cow;

use docmeleon_core::{Error, How, Length, What};
use docmeleon_text::{Block, Inline, InlineKind, Paragraph, Picture, PictureId, PictureKind, PlacedPicture};

use crate::attributes::{self, Beside, Size, id};
use crate::bytes::{Bytes, Record, Records, long_at};
use crate::file::Parts;
use crate::letters;
use crate::pictures;
use crate::pool::Attribute;
use crate::read::{Flow, Reader};

/// What a record says of a frame, a cell or a page.
#[derive(Clone, Debug, Default)]
pub(crate) struct Format<'a>(pub(crate) Vec<Attribute<'a>>);

/// An attribute of a stretch of text.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Stretch<'a> {
    pub(crate) attribute: Attribute<'a>,
    pub(crate) start: Option<u16>,
    pub(crate) end: Option<u16>,
}

impl<'a> Stretch<'a> {
    pub(crate) fn of(record: &Record<'a>) -> Option<Stretch<'a>> {
        const HAS_START: u8 = 0x10;
        const HAS_END: u8 = 0x20;
        let mut split = record.split()?;
        let (id, version) = (split.fixed.word()?, split.fixed.word()?);
        let start = if split.flags & HAS_START != 0 { Some(split.fixed.word()?) } else { None };
        let end = if split.flags & HAS_END != 0 { Some(split.fixed.word()?) } else { None };
        Some(Stretch { attribute: Attribute { id, version, data: split.rest.0 }, start, end })
    }
}

impl<'a> Format<'a> {
    pub(crate) fn of(records: &'a [u8]) -> Format<'a> {
        let own = Records::new(records).filter(|record| record.kind == b'A');
        Format(own.filter_map(|record| Stretch::of(&record)).map(|own| own.attribute).collect())
    }

    pub(crate) fn get(&self, id: u16) -> Option<&Attribute<'a>> {
        self.0.iter().rev().find(|own| own.id == id)
    }

    /// How many bytes it takes here.
    pub(crate) fn size_in_memory(&self) -> usize {
        self.0.len() * size_of::<Attribute<'_>>()
    }

    pub(crate) fn size(&self) -> Option<Size> {
        self.get(id::SIZE).and_then(attributes::size)
    }

    pub(crate) fn beside(&self) -> Beside {
        self.get(id::BESIDE).and_then(attributes::beside).unwrap_or_default()
    }

    pub(crate) fn above(&self) -> [i64; 2] {
        self.get(id::ABOVE).and_then(attributes::above).unwrap_or_default()
    }
}

/// The attributes in a record that has a set of them, with a name before it or not.
pub(crate) fn format_of<'a>(record: &Record<'a>) -> Format<'a> {
    let Some(split) = record.split() else { return Format::default() };
    let set = |data: &'a [u8]| {
        Records::new(data).next().filter(|own| own.kind == b'S').map(|own| Format::of(own.body))
    };
    let mut rest = split.rest;
    let own = set(rest.0).or_else(|| {
        rest.words()?;
        set(rest.0)
    });
    own.unwrap_or_default()
}

/// Where a frame hangs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Anchor {
    /// Beside a paragraph.
    Paragraph,
    /// In the line, like a letter.
    Letter,
    /// On the page with this number.
    Page(u16),
}

/// A frame that was read.
pub(crate) struct Frame {
    pub(crate) anchor: Anchor,
    /// How far it is from the top, and from the left.
    pub(crate) place: [i64; 2],
    pub(crate) blocks: Vec<Block>,
    pub(crate) what: What,
}

fn anchor(format: &Format<'_>) -> Anchor {
    let Some(own) = format.get(id::ANCHOR) else { return Anchor::Paragraph };
    match own.data {
        [1, ..] => Anchor::Letter,
        [2, page] => Anchor::Page((*page).into()),
        [2, first, second, ..] if own.version == 0 => Anchor::Page(u16::from_le_bytes([*first, *second])),
        [2, first, second, ..] => Anchor::Page(u16::from_be_bytes([first & 0x7f, *second])),
        _ => Anchor::Paragraph,
    }
}

impl<'a> Reader<'a> {
    /// A frame. None if it is a drawing.
    pub(crate) fn frame(&mut self, record: &Record<'a>, flow: &Flow) -> Result<Option<Frame>, Error> {
        if record.kind == b'o' {
            self.lose(What::Object, How::Dropped);
            return Ok(None);
        }
        let format = format_of(record);
        let size = format.size().unwrap_or_default();
        let width = if size.width > 0 { size.width } else { flow.width };
        let place = [id::DOWN, id::ACROSS]
            .map(|id| format.get(id).and_then(attributes::place).map_or(0, |place| place.0));
        let mut what = What::Object;
        let mut blocks = Vec::new();
        if let Some(text) = format.get(id::TEXT) {
            let inner = Flow { width, frame: Some([size.width, size.height]), ..Flow::new(false) };
            blocks = self.story(text.data, &inner)?;
        }
        if blocks.iter().all(|block| matches!(block, Block::Paragraph(own) if own.is_empty())) {
            blocks.clear();
        }
        if blocks.iter().any(|block| matches!(block, Block::Table(_))) {
            what = What::Table;
        } else if only_picture(&blocks) {
            what = What::Picture;
        }
        Ok(Some(Frame { anchor: anchor(&format), place, blocks, what }))
    }

    /// A picture by itself in a frame.
    pub(crate) fn picture(&mut self, record: &Record<'a>, flow: &Flow) -> Result<Option<Block>, Error> {
        /// It is in this file.
        const IS_HERE: u8 = 0x10;
        let Some(mut split) = record.split() else { return Ok(None) };
        let name = letters::text(self.parts.set, split.rest.words().unwrap_or_default());
        let picture = if split.flags & IS_HERE != 0 {
            self.stored(&format!("{}{name}", Parts::PICTURES))?
        } else {
            None
        };
        let Some(picture) = picture else {
            // It is in a file of its own, or a drawing of StarOffice's.
            self.lose(What::Picture, How::Dropped);
            return Ok(None);
        };
        let is_cut = |data: &[u8]| data.iter().any(|&byte| byte != 0);
        for own in Records::new(split.rest.0).filter(|own| own.kind == b'S') {
            let format = Format::of(own.body);
            if format.0.iter().any(|own| own.id >= id::CROP && is_cut(own.data)) {
                self.lose(What::Picture, How::Approximated);
            }
        }
        Ok(Some(placed(picture, flow)))
    }

    /// The object of another program, of which only the picture stays.
    pub(crate) fn object(&mut self, record: &Record<'a>, flow: &Flow) -> Result<Option<Block>, Error> {
        let name = letters::text(self.parts.set, Bytes(record.body).words().unwrap_or_default());
        let picture = self.stored(&format!("{name}/\u{2}OlePres000"))?;
        self.lose(What::Object, if picture.is_some() { How::Replaced } else { How::Dropped });
        Ok(picture.map(|picture| placed(picture, flow)))
    }

    /// The picture in a stream.
    fn stored(&mut self, name: &str) -> Result<Option<PictureId>, Error> {
        if let Some(known) = self.pictures.get(name) {
            return Ok(*known);
        }
        // To look for a stream by its name takes longer the more there are.
        let parts = self.parts;
        let stream = match &parts.ole {
            Some(ole) => {
                self.budget.work(100 * ole.names().count())?;
                ole.stream(name, &mut self.budget)?.map(|stream| stream.data)
            }
            None => parts.pictures.get(name).map(|&data| Cow::Borrowed(data)),
        };
        let found = match stream {
            Some(data) if name.ends_with("OlePres000") => {
                presentation(&data).map(|(kind, data)| (kind, data.to_vec()))
            }
            Some(data) => pictures::find(&data, &mut self.budget)?,
            None => None,
        };
        let id = match found {
            Some((kind, data)) => {
                self.budget.memory(data.len() + size_of::<Picture>())?;
                self.document.pictures.push(Picture { kind, data: data.into() });
                Some(PictureId(self.document.pictures.len() as u32 - 1))
            }
            None => None,
        };
        self.pictures.insert(name.to_owned(), id);
        Ok(id)
    }
}

/// What an object looks like, as OLE keeps it: what kind of picture it is, what it was made for, its size, and the picture.
fn presentation(data: &[u8]) -> Option<(PictureKind, &[u8])> {
    let kind = match long_at(data, 4)? {
        3 => PictureKind::Wmf,
        8 => PictureKind::Dib,
        14 => PictureKind::Emf,
        _ => return None,
    };
    let device = long_at(data, 8)?.max(4) as usize;
    let at = device.checked_add(8 + 16)?;
    let len = long_at(data, at.checked_add(8)?)? as usize;
    let data = data.get(at + 12..)?;
    // A metafile with nothing in it is hardly more than its header.
    Some((kind, &data[..len.min(data.len())])).filter(|(_, data)| data.len() > 40)
}

fn placed(picture: PictureId, flow: &Flow) -> Block {
    let mut placed = PlacedPicture::new(picture);
    if let Some([width, height]) = flow.frame.filter(|size| size.iter().all(|&side| side > 0)) {
        (placed.width, placed.height) = (Some(Length::twips(width)), Some(Length::twips(height)));
    }
    let inlines = vec![Inline::new(InlineKind::Picture(placed))];
    Block::Paragraph(Paragraph { inlines, ..Paragraph::default() })
}

/// Whether a frame has a picture and nothing else.
pub(crate) fn only_picture(blocks: &[Block]) -> bool {
    let is_picture =
        |own: &Paragraph| matches!(&own.inlines[..], [one] if matches!(one.kind, InlineKind::Picture(_)));
    matches!(blocks, [Block::Paragraph(own)] if own.label.is_none() && is_picture(own))
}
