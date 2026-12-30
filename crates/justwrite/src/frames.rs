//! What is in frames: text, a table or a picture.

use docmeleon_core::{Error, How, What};
use docmeleon_text::{Block, Picture, PictureId, PictureKind, PlacedPicture};

use crate::file::word;
use crate::objects::{Frame, twips};
use crate::parts::{DOCUMENT, PICTURE, TABLE};
use crate::read::Reader;

/// What a bitmap begins with, and a picture of Windows.
const BITMAP: &[u8] = &[40, 0, 0, 0];
const METAFILE: &[u8] = &[1, 0, 9, 0];

/// What a frame shows.
pub(crate) enum Shown {
    /// A picture.
    Picture(PlacedPicture),
    /// Paragraphs or a table, and what of them is only about right as they do not stand in a frame.
    Blocks(Vec<Block>, What),
}

impl Reader<'_> {
    /// What is in a frame.
    pub(crate) fn frame(
        &mut self,
        frame: &Frame,
        depth: usize,
        numbers: u16,
    ) -> Result<Option<Shown>, Error> {
        let (kind, id) = frame.content;
        let place = self.place;
        let shown = match kind {
            DOCUMENT => {
                let parts = self.story(id, depth + 1, numbers)?;
                let blocks: Vec<Block> = parts.into_iter().flat_map(|part| part.blocks).collect();
                // The bars and lines of a letterhead are frames without text.
                let is_bare = blocks.iter().all(|block| match block {
                    Block::Paragraph(paragraph) => paragraph.is_empty(),
                    Block::Table(_) => false,
                });
                if is_bare {
                    self.lose(What::Own, How::Dropped);
                }
                (!is_bare).then_some(Shown::Blocks(blocks, What::Object))
            }
            TABLE => self.table(id)?.map(|table| Shown::Blocks(vec![Block::Table(table)], What::Table)),
            PICTURE => self.picture(id)?.map(Shown::Picture),
            _ => {
                self.lose(What::Object, How::Dropped);
                None
            }
        };
        self.place = place;
        Ok(shown)
    }

    /// A picture, and how large it is where it stands.
    fn picture(&mut self, id: u16) -> Result<Option<PlacedPicture>, Error> {
        let picture = match self.pictures.get(&id) {
            Some(picture) => *picture,
            None => {
                let mut found = None;
                for number in self.parts.numbers(PICTURE, id).into_iter().filter(|number| *number != 1) {
                    let Some(data) = self.data((PICTURE, id, number))? else { continue };
                    let kind = if data.starts_with(BITMAP) {
                        PictureKind::Dib
                    } else if data.starts_with(METAFILE) {
                        PictureKind::Wmf
                    } else {
                        continue;
                    };
                    self.budget.memory(data.len())?;
                    found = Some(PictureId(self.document.pictures.len() as u32));
                    self.document.pictures.push(Picture { kind, data: data[..].into() });
                    break;
                }
                self.pictures.insert(id, found);
                found
            }
        };
        let Some(picture) = picture else {
            self.lose(What::Picture, How::Dropped);
            return Ok(None);
        };
        // The size of the frame, and the room between its edges and the picture.
        let record = self.data((PICTURE, id, 1))?.unwrap_or_default();
        let side = |size: usize, one: usize, other: usize| {
            let room = u32::from(word(&record, one)) + u32::from(word(&record, other));
            u32::from(word(&record, size)).checked_sub(room).filter(|size| *size > 0).map(twips)
        };
        let (width, height) = (side(0, 4, 8), side(2, 6, 10));
        Ok(Some(PlacedPicture { width, height, ..PlacedPicture::new(picture) }))
    }
}
