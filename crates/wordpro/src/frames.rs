//! Frames: texts, tables and pictures in the text or beside it.

use std::borrow::Cow;

use docmeleon_core::{Error, How, Length, What};
use docmeleon_text::{
    Block, Inline, InlineKind, Paragraph, Picture, PictureId, PictureKind, PlacedPicture, Sides,
};

use crate::layouts::Layout;
use crate::objects::{Id, tag};
use crate::read::{Flow, Reader, is_blank};

/// A picture of the document, and how wide and high it is by itself, if that is easily seen.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Stored {
    picture: PictureId,
    shape: Option<[i64; 2]>,
}

impl<'a> Reader<'a> {
    /// What stands in the frame that the text names.
    pub(crate) fn frame(&mut self, id: Option<Id>, flow: &mut Flow) -> Result<Vec<Block>, Error> {
        /// Those that stand in the line, and those that take a paragraph's place.
        const IN_LINE: u8 = 3;
        const AS_PARAGRAPH: u8 = 4;
        let Some(frame) = self.layouts.get(id) else {
            self.damage();
            return Ok(Vec::new());
        };
        let blocks = self.placed(frame, flow)?;
        let relation = self.layouts.inherited(frame, Layout::relation);
        if frame.tag != tag::TABLE_FRAME
            && !blocks.is_empty()
            && relation.is_some_and(|(kind, ..)| !matches!(kind, IN_LINE | AS_PARAGRAPH))
        {
            self.lose(What::Object, How::Approximated);
        }
        Ok(blocks)
    }

    /// What stands in a frame, or in those of a group.
    pub(crate) fn placed(&mut self, frame: &'a Layout<'a>, flow: &mut Flow) -> Result<Vec<Block>, Error> {
        if frame.tag == tag::GROUP {
            let mut within = self.within(frame)?;
            within.sort_by_key(|own| own.top());
            let mut blocks = Vec::new();
            for own in within {
                if own.tag == tag::GROUP {
                    // The program makes no group of groups.
                    self.damage();
                } else {
                    blocks.extend(self.placed(own, flow)?);
                }
            }
            return Ok(blocks);
        }
        let margins = self.layouts.inherited(frame, Layout::margins).unwrap_or_default();
        let width = self.layouts.inherited(frame, Layout::size).map_or(flow.width, |[width, _]| width);
        let mut inner = flow.inner(width - margins[0] - margins[2]);
        let blocks = self.content(frame, &mut inner)?;
        flow.numbers = inner.numbers;
        Ok(blocks)
    }

    /// What is in a layout.
    pub(crate) fn content(&mut self, of: &Layout<'a>, flow: &mut Flow) -> Result<Vec<Block>, Error> {
        let Some((kind, _)) = self.objects.any(of.content) else { return Ok(Vec::new()) };
        match kind {
            tag::STORY => {
                let blocks = self.text(of.content, flow)?;
                let is_cell = matches!(of.tag, tag::CELL | tag::JOINED_CELL);
                if is_cell || !is_blank(&blocks) {
                    return Ok(blocks);
                }
                let lines = self.layouts.inherited(of, Layout::borders);
                if lines.is_some_and(|lines| lines != Sides::default()) {
                    // A box, or a line.
                    self.lose(What::Object, How::Dropped);
                }
                Ok(Vec::new())
            }
            tag::WHOLE_TABLE => Ok(self.table(of, flow)?.map(Block::Table).into_iter().collect()),
            tag::GRAPHIC => Ok(self.picture(of)?.into_iter().collect()),
            _ => {
                self.lose(What::Object, How::Dropped);
                Ok(Vec::new())
            }
        }
    }

    fn picture(&mut self, frame: &Layout<'a>) -> Result<Option<Block>, Error> {
        /// How its size is found: it is as large as the frame, or as it says itself. Else it is as large as it is.
        const AS_FRAME: u16 = 2;
        const AS_SAID: u16 = 4 | 8;
        const KEEPS_SHAPE: u16 = 0x10;
        let Some(stored) = frame.content.map(|id| self.stored(id)).transpose()?.flatten() else {
            self.lose(What::Picture, How::Dropped);
            return Ok(None);
        };
        let margins = self.layouts.inherited(frame, Layout::margins).unwrap_or_default();
        let room = self
            .layouts
            .inherited(frame, Layout::size)
            .map(|[width, height]| [width - margins[0] - margins[2], height - margins[1] - margins[3]])
            .filter(|room| room.iter().all(|side| *side > Length::ZERO));
        let mut placed = PlacedPicture::new(stored.picture);
        let scale = self.layouts.inherited(frame, Layout::scale);
        let mut size = None;
        match scale {
            Some(scale)
                if scale.kind & AS_SAID != 0 && scale.size.iter().all(|side| *side > Length::ZERO) =>
            {
                size = Some(scale.size);
                // The frame shows no more than there is room for, unless it grows with what is in it.
                let own = frame.size().and(room);
                let cut = |at: usize| {
                    let all = scale.size[at];
                    let grows = at == 1 && !frame.has_own_height();
                    let room = own.filter(|_| !grows).map_or(all, |room| room[at]);
                    let before = (Length::ZERO - scale.start[at]).max(Length::ZERO);
                    let after = (all - before - room).max(Length::ZERO);
                    if before + after >= all || before + after < Length::points(1) {
                        [Length::ZERO; 2]
                    } else {
                        [before, after]
                    }
                };
                let ([left, right], [top, bottom]) = (cut(0), cut(1));
                placed.crop = Sides { left, right, top, bottom };
                size = size.map(|[width, height]| [width - left - right, height - top - bottom]);
            }
            Some(scale) if scale.kind & AS_FRAME != 0 => {
                size = room;
                if let (Some([width, height]), Some([wide, high]), true) =
                    (room, stored.shape, scale.kind & KEEPS_SHAPE != 0)
                {
                    let as_wide = [width, width.scaled(high, wide)];
                    let as_high = [height.scaled(wide, high), height];
                    size = Some(if as_wide[1] <= height { as_wide } else { as_high });
                }
            }
            _ => {}
        }
        if let Some([width, height]) = size.filter(|size| size.iter().all(|side| *side > Length::ZERO)) {
            (placed.width, placed.height) = (Some(width), Some(height));
        }
        self.budget.memory(size_of::<Block>() + size_of::<Inline>())?;
        let inlines = vec![Inline::new(InlineKind::Picture(placed))];
        Ok(Some(Block::Paragraph(Paragraph { inlines, ..Paragraph::default() })))
    }

    /// The picture of a graphic, if it is of a kind that documents have.
    fn stored(&mut self, id: Id) -> Result<Option<Stored>, Error> {
        if let Some(known) = self.pictures.get(&id) {
            return Ok(*known);
        }
        let data = self.parts.picture(id, &mut self.budget)?;
        let mut found = data.as_deref().and_then(kind);
        let looked;
        if found.is_none() {
            // How it looked is better than nothing.
            looked = self.parts.snapshot(id, &mut self.budget)?;
            found = looked.as_deref().and_then(snapshot).and_then(kind);
            if found.is_some() {
                self.lose(What::Picture, How::Approximated);
            }
        }
        let stored = match found {
            Some((kind, data, shape)) => {
                self.budget.memory(2 * data.len() + size_of::<Picture>())?;
                self.document.pictures.push(Picture { kind, data: data.into() });
                Some(Stored { picture: PictureId(self.document.pictures.len() as u32 - 1), shape })
            }
            None => None,
        };
        self.pictures.insert(id, stored);
        Ok(stored)
    }
}

/// The file with a bitmap in what the program keeps of how a picture looked: behind a head, which is not always as long, stands the
/// length of the file.
fn snapshot(data: &[u8]) -> Option<&[u8]> {
    const HEAD: std::ops::Range<usize> = 60..100;
    HEAD.filter_map(|at| data.get(at..)?.split_first_chunk()).find_map(|(len, file)| {
        (u32::from_le_bytes(*len) as usize == file.len() && file.starts_with(b"BM")).then_some(file)
    })
}

/// A kind of picture, its bytes, and its shape.
type Known<'b> = (PictureKind, Cow<'b, [u8]>, Option<[i64; 2]>);

/// What a picture is by its first bytes, and those of its bytes that are the picture. The program's own drawings no document has.
fn kind(data: &[u8]) -> Option<Known<'_>> {
    const PLACEABLE: &[u8] = &[0xd7, 0xcd, 0xc6, 0x9a];
    const PLACEABLE_HEADER: usize = 22;
    const FILE_HEADER: usize = 14;
    let i16_at = |at: usize| Some(i64::from(i16::from_le_bytes(*data.get(at..)?.first_chunk()?)));
    let i32_at = |at: usize| Some(i64::from(i32::from_le_bytes(*data.get(at..)?.first_chunk()?)));
    let as_it_is = |kind| Some((kind, Cow::Borrowed(data), None));
    let shape = |width: Option<i64>, height: Option<i64>| {
        Some([width?.abs(), height?.abs()]).filter(|shape| shape.iter().all(|side| *side > 0))
    };
    match data {
        [b'B', b'M', ..] => {
            let picture = data.get(FILE_HEADER..).filter(|data| !data.is_empty())?;
            Some((PictureKind::Dib, picture.into(), shape(i32_at(18), i32_at(22))))
        }
        [b'G', b'I', b'F', b'8', ..] => as_it_is(PictureKind::Gif),
        [b'I', b'I', 42, 0, ..] | [b'M', b'M', 0, 42, ..] => as_it_is(PictureKind::Tiff),
        [0xff, 0xd8, 0xff, ..] => as_it_is(PictureKind::Jpeg),
        [0xff, b'W', b'P', b'C', ..] => as_it_is(PictureKind::Wpg),
        [0x89, b'P', b'N', b'G', ..] => as_it_is(PictureKind::Png),
        [1 | 2, 0, 9, 0, 0, 1 | 3, ..] => as_it_is(PictureKind::Wmf),
        _ if data.starts_with(PLACEABLE) => {
            let picture = data.get(PLACEABLE_HEADER..).filter(|data| !data.is_empty())?;
            let apart = |from: usize, to: usize| Some(i16_at(to)? - i16_at(from)?);
            Some((PictureKind::Wmf, picture.into(), shape(apart(6, 10), apart(8, 12))))
        }
        _ => None,
    }
}
