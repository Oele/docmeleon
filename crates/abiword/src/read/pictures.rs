//! Pictures, whose bytes stand at the end of a file.

use docmeleon_core::{Error, How, Length, What};
use docmeleon_packing::base64;
use docmeleon_packing::units::length;
use docmeleon_packing::xml::Element;
use docmeleon_text::{InlineKind, Picture, PictureId, PictureKind, PlacedPicture, Sides};

use super::Reader;
use crate::names::{Names, Of};
use crate::props::pairs;

impl Reader<'_> {
    /// A picture in the text, with its size and what is said of it.
    pub(super) fn picture(
        &mut self,
        element: &Element<Of>,
        name: Option<&str>,
        size: [&str; 2],
    ) -> Result<Option<InlineKind>, Error> {
        let id = match name {
            Some(name) => self.picture_of(name)?,
            None => None,
        };
        let Some(id) = id else {
            self.lose(What::Picture, How::Dropped);
            return Ok(None);
        };
        let mut placed = PlacedPicture::new(id);
        for (name, value) in pairs(element.attr("props").unwrap_or_default()) {
            let value = length(value);
            match name {
                "cropl" => placed.crop.left = value.unwrap_or_default(),
                "cropr" => placed.crop.right = value.unwrap_or_default(),
                "cropt" => placed.crop.top = value.unwrap_or_default(),
                "cropb" => placed.crop.bottom = value.unwrap_or_default(),
                _ => {
                    let value = value.filter(|side| *side > Length::ZERO);
                    if name == size[0] {
                        placed.width = value;
                    } else if name == size[1] {
                        placed.height = value;
                    }
                }
            }
        }
        if placed.crop != Sides::default() {
            // What is cut off is said of the picture as it is by itself, and the size is what is left of it.
            let natural = self.document.pictures[id.0 as usize].natural_size();
            placed.crop = shown_crop(&placed, natural).unwrap_or_else(|| {
                self.lose(What::Picture, How::Approximated);
                Sides::default()
            });
        }
        let said =
            ["alt", "title"].into_iter().filter_map(|name| element.attr(name)).find(|text| !text.is_empty());
        if let Some(text) = said {
            self.budget.memory(text.len() + 16)?;
            placed.description = Some(text.into());
        }
        Ok(Some(InlineKind::Picture(placed)))
    }

    /// A picture by the name of its data.
    fn picture_of(&mut self, name: &str) -> Result<Option<PictureId>, Error> {
        if let Some(id) = self.pictures.get(name) {
            return Ok(*id);
        }
        let mut id = None;
        if let Some(data) = self.data.get(name) {
            let text = data.from.clone().text();
            self.budget.work(text.len())?;
            self.budget.memory(2 * text.len())?;
            let bytes =
                if data.is_base64 { base64::decode(&text) } else { text.trim_start().as_bytes().to_vec() };
            if let Some((kind, bytes)) = PictureKind::in_file(&bytes, &data.kind) {
                self.budget.memory(bytes.len() + 2 * size_of::<Picture>() + 16)?;
                id = Some(PictureId(self.document.pictures.len() as u32));
                self.document.pictures.push(Picture { kind, data: bytes.into() });
            }
        }
        self.budget.memory(2 * name.len() + 100)?;
        self.pictures.insert(name.to_owned(), id);
        Ok(id)
    }
}

/// What is cut off as large as the rest is shown.
fn shown_crop(placed: &PlacedPicture, natural: Option<[Length; 2]>) -> Option<Sides<Length>> {
    let [width, height] = natural?;
    let Sides { top, right, bottom, left } = placed.crop;
    let part = |cut: Length, shown: Option<Length>, whole: Length, other: Length| {
        let rest = whole - cut - other;
        (rest > Length::ZERO).then(|| shown.unwrap_or(rest).scaled(cut.smallest(), rest.smallest()))
    };
    Some(Sides {
        top: part(top, placed.height, height, bottom)?,
        bottom: part(bottom, placed.height, height, top)?,
        left: part(left, placed.width, width, right)?,
        right: part(right, placed.width, width, left)?,
    })
}
