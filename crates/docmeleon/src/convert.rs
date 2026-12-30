//! Pictures of old kinds in a document become pictures of today.

use docmeleon_core::{Budget, Error, Length, Limits, Losses};
use docmeleon_pictures::{Form, Kind, convert_within};
use docmeleon_text::{Block, Document, Inline, InlineKind, Picture, PictureKind, PlacedPicture};

/// Converts the pictures in a document that a program does not show, for whom `shown` are the kinds that it does: a browser shows
/// PNG, JPEG, GIF and SVG, and [`Format::shown_pictures`](crate::Format::shown_pictures) says it of the programs that open a format.
///
/// PICT, Windows metafiles, bitmaps of Windows, WordPerfect's graphics, GEM's metafiles and bitmaps, and pictures of the Amiga can be
/// converted: to PNG if there is only a bitmap in it, to JPEG if there is only a photograph, and else to SVG. A picture stays what it is
/// if that is not a kind that is shown, if it cannot be read, or if it would cost more than there is left. What the new pictures do not
/// have is in the losses. If there is an error, the document is as it was.
///
/// ```
/// use docmeleon::{Document, Limits, convert_pictures, text::PictureKind::*};
///
/// let mut document = Document::default();
/// let losses = convert_pictures(&mut document, &[Png, Jpeg, Gif, Svg], &Limits::default())?;
/// assert!(losses.is_empty());
/// # Ok::<(), docmeleon::Error>(())
/// ```
pub fn convert_pictures(
    document: &mut Document,
    shown: &[PictureKind],
    limits: &Limits,
) -> Result<Losses, Error> {
    let mut budget = Budget::new(limits);
    budget.memory(document.pictures.len().saturating_mul(size_of::<Option<New>>()))?;
    // Changes nothing yet: whether there is enough for all of it.
    Placer { new: &[], budget: &mut budget.clone() }.document(document)?;
    let mut placing = budget.clone();
    let mut losses = Losses::new();
    let new: Vec<_> =
        document.pictures.iter().map(|picture| converted(picture, shown, &mut budget, &mut losses)).collect();
    Placer { new: &new, budget: &mut placing }.document(document)?;
    for (picture, new) in document.pictures.iter_mut().zip(new) {
        if let Some(new) = new {
            *picture = new.picture;
        }
    }
    Ok(losses)
}

/// What a picture becomes.
struct New {
    picture: Picture,
    /// How wide and high it was by itself.
    size: Option<[Length; 2]>,
}

fn converted(
    picture: &Picture,
    shown: &[PictureKind],
    budget: &mut Budget,
    losses: &mut Losses,
) -> Option<New> {
    let kind = match picture.kind {
        PictureKind::Dib => Kind::Dib,
        PictureKind::Pict => Kind::Pict,
        PictureKind::Wmf => Kind::Wmf,
        PictureKind::Wpg => Kind::Wpg,
        PictureKind::Gem => Kind::Gem,
        PictureKind::GemImage => Kind::GemImage,
        PictureKind::Ilbm => Kind::Ilbm,
        _ => return None,
    };
    if shown.contains(&picture.kind) {
        return None;
    }
    let (made, lost) = convert_within(kind, &picture.data, budget).ok()?;
    let kind = match made.form {
        Form::Png => PictureKind::Png,
        Form::Jpeg => PictureKind::Jpeg,
        Form::Svg => PictureKind::Svg,
    };
    if !shown.contains(&kind) {
        return None;
    }
    losses.append(&lost);
    let size = picture.natural_size().or(made.size.map(|(width, height)| [width, height]));
    Some(New { picture: Picture { kind, data: made.data.into() }, size })
}

/// Goes by all places where a picture stands, and says there how large the old one was if nothing did.
struct Placer<'a> {
    new: &'a [Option<New>],
    budget: &'a mut Budget,
}

impl Placer<'_> {
    fn document(&mut self, document: &mut Document) -> Result<(), Error> {
        for section in &mut document.sections {
            for bands in [&mut section.headers, &mut section.footers] {
                for blocks in [&mut bands.other, &mut bands.first, &mut bands.even].into_iter().flatten() {
                    self.blocks(blocks, 1)?;
                }
            }
            self.blocks(&mut section.blocks, 1)?;
        }
        for note in &mut document.notes {
            self.blocks(&mut note.blocks, 1)?;
        }
        Ok(())
    }

    fn blocks(&mut self, blocks: &mut [Block], depth: usize) -> Result<(), Error> {
        self.budget.depth(depth)?;
        for block in blocks {
            self.budget.work(1)?;
            match block {
                Block::Paragraph(p) => {
                    if let Some(label) = &mut p.label {
                        self.inlines(&mut label.inlines, depth + 1)?;
                    }
                    self.inlines(&mut p.inlines, depth + 1)?;
                }
                Block::Table(table) => {
                    for cell in table.rows.iter_mut().flat_map(|row| &mut row.cells) {
                        self.blocks(&mut cell.blocks, depth + 1)?;
                    }
                }
            }
        }
        Ok(())
    }

    fn inlines(&mut self, inlines: &mut [Inline], depth: usize) -> Result<(), Error> {
        self.budget.depth(depth)?;
        for inline in inlines {
            self.budget.work(1)?;
            match &mut inline.kind {
                InlineKind::Picture(placed) => self.place(placed),
                InlineKind::Field(field) => self.inlines(&mut field.result, depth + 1)?,
                _ => {}
            }
        }
        Ok(())
    }

    fn place(&self, placed: &mut PlacedPicture) {
        let new = self.new.get(placed.picture.0 as usize).and_then(Option::as_ref);
        let Some([width, height]) = new.and_then(|new| new.size) else { return };
        let like =
            |known: Length, [own, other]: [Length; 2]| known.scaled(other.smallest(), own.smallest().max(1));
        (placed.width, placed.height) = match (placed.width, placed.height) {
            (None, None) => (Some(width), Some(height)),
            (Some(own), None) => (Some(own), Some(like(own, [width, height]))),
            (None, Some(own)) => (Some(like(own, [height, width])), Some(own)),
            known => known,
        };
    }
}
