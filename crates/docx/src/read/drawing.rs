//! Pictures: in drawings of today (ECMA-376 part 1, 20 and 21) and of before 2010 (part 4, 19).

use std::collections::HashMap;
use std::sync::Arc;

use docmeleon_core::{Budget, Error, Length, divide};
use docmeleon_packing::zip::gunzip;
use docmeleon_text::{Picture, PictureId, PictureKind, PlacedPicture, Sides};

use super::package::{Package, Text};
use super::properties::{PARTS, decimal, number};
use crate::names::{Element, Node, Of};

/// Parts of a whole in which what is cut off is counted.
const WHOLE: i64 = 1_000_000;
/// The widest and highest that a picture may be.
const LARGEST: Length = Length::twips(1_000_000);

/// The pictures of a file: each part is one in the document, however often it is shown.
#[derive(Debug, Default)]
pub(super) struct Pictures {
    known: HashMap<String, Option<PictureId>>,
}

impl Pictures {
    /// The picture in the part of this name; none if it is of a kind that is not known.
    fn get(
        &mut self,
        name: &str,
        package: &Package,
        pictures: &mut Vec<Picture>,
        budget: &mut Budget,
    ) -> Result<Option<PictureId>, Error> {
        if let Some(known) = self.known.get(name) {
            return Ok(*known);
        }
        let data = package.part(name, budget)?.map(|(data, _)| data).unwrap_or_default();
        let picture = match gunzip(&data, budget)? {
            Some(data) => picture_of(&data, budget)?,
            None => picture_of(&data, budget)?,
        };
        let id = picture.map(|picture| {
            pictures.push(picture);
            PictureId(pictures.len() as u32 - 1)
        });
        budget.memory(name.len() + size_of::<(String, Picture)>())?;
        self.known.insert(name.to_owned(), id);
        Ok(id)
    }

    /// A picture where it stands.
    pub(super) fn place(
        &mut self,
        place: Place,
        package: &Package,
        pictures: &mut Vec<Picture>,
        budget: &mut Budget,
    ) -> Result<Option<PlacedPicture>, Error> {
        let Some(name) = &place.part else { return Ok(None) };
        let Some(id) = self.get(name, package, pictures, budget)? else { return Ok(None) };
        let [width, height] = place.size.map(|side| side.map(|side| side.min(LARGEST)));
        let [top, right, bottom, left] = place.crop;
        // What is cut off is a part of all of it, and of that the size here is what is left.
        let cut = |shown: Option<Length>, ends: [i64; 2]| {
            let rest = WHOLE - ends[0] - ends[1];
            let is_some = rest > WHOLE / 1000 && ends.iter().all(|end| end.abs() < 100 * WHOLE);
            ends.map(|end| match shown {
                Some(shown) if is_some => shown.scaled(end, rest),
                _ => Length::ZERO,
            })
        };
        let ([left, right], [top, bottom]) = (cut(width, [left, right]), cut(height, [top, bottom]));
        Ok(Some(PlacedPicture {
            width,
            height,
            crop: Sides { top, right, bottom, left },
            ..PlacedPicture::new(id)
        }))
    }
}

/// What kind of picture a file is, and the file as the model has it.
fn picture_of(data: &[u8], budget: &mut Budget) -> Result<Option<Picture>, Error> {
    let at = |at: usize, bytes: &[u8]| data.get(at..).is_some_and(|rest| rest.starts_with(bytes));
    let begins = |bytes: &[u8]| data.starts_with(bytes);
    let is_pict = |from: usize| at(from + 10, &[0, 0x11, 2, 0xff]) || at(from + 10, &[0x11, 1]);
    let (kind, from) = match () {
        () if begins(b"\x89PNG") => (PictureKind::Png, 0),
        () if begins(&[0xff, 0xd8, 0xff]) => (PictureKind::Jpeg, 0),
        () if begins(b"GIF8") => (PictureKind::Gif, 0),
        () if begins(b"II*\0") || begins(b"MM\0*") => (PictureKind::Tiff, 0),
        () if begins(b"BM") && data.len() > 14 + 12 => (PictureKind::Dib, 14),
        () if begins(&[1, 0, 0, 0]) && at(40, b" EMF") => (PictureKind::Emf, 0),
        () if begins(&[0xd7, 0xcd, 0xc6, 0x9a]) && data.len() > 22 => (PictureKind::Wmf, 22),
        () if begins(&[1, 0, 9, 0]) || begins(&[2, 0, 9, 0]) => (PictureKind::Wmf, 0),
        () if begins(&[0xff, b'W', b'P', b'C']) => (PictureKind::Wpg, 0),
        () if is_pict(512) => (PictureKind::Pict, 512),
        () if is_pict(0) => (PictureKind::Pict, 0),
        () if is_svg(data) => (PictureKind::Svg, 0),
        () => return Ok(None),
    };
    budget.memory(data.len())?;
    Ok(Some(Picture { kind, data: Arc::from(&data[from..]) }))
}

fn is_svg(data: &[u8]) -> bool {
    let begin = String::from_utf8_lossy(&data[..data.len().min(1000)]);
    begin.trim_start_matches('\u{feff}').trim_start().starts_with('<') && begin.contains("<svg")
}

/// A drawing while it is read.
#[derive(Clone, Debug)]
pub(super) struct Drawing {
    /// How large it is.
    size: [Option<Length>; 2],
    /// How large what is in a group is, by how much of the group's own measure.
    scale: [(i64, i64); 2],
    /// It does not stand in a line of the text.
    pub(super) floats: bool,
    /// What it shows, in words.
    pub(super) description: Option<Arc<str>>,
    /// How many pictures and text boxes were in it.
    pub(super) found: usize,
}

impl Default for Drawing {
    fn default() -> Drawing {
        Drawing { size: [None; 2], scale: [(1, 1); 2], floats: false, description: None, found: 0 }
    }
}

/// A picture in a drawing: its part, how large it is, and which parts of it are cut off at the top, right, bottom and left.
#[derive(Debug, Default)]
pub(super) struct Place {
    part: Option<String>,
    size: [Option<Length>; 2],
    crop: [i64; 4],
    /// It is turned, or shown as in a mirror.
    pub(super) is_turned: bool,
}

fn pair(e: &Element, names: [&str; 2]) -> [Option<i64>; 2] {
    names.map(|name| e.get(name)?.trim().parse().ok().filter(|n| (1..1 << 40).contains(n)))
}

/// Parts of a whole: "12.5%", a hundred thousandth without a sign, or one of 65536 with an `f` behind it.
fn part(text: &str, usual: i64) -> i64 {
    let text = text.trim();
    let (n, of) = match (text.strip_suffix('%'), text.strip_suffix('f')) {
        (Some(n), _) => (n, 100),
        (_, Some(n)) => (n, 65_536),
        _ => (text, usual),
    };
    let n = decimal(n).unwrap_or(0);
    divide(i128::from(n) * i128::from(WHOLE), i128::from(of) * i128::from(PARTS))
}

impl Drawing {
    /// Takes what an element says of the drawing.
    pub(super) fn take(&mut self, e: &Element) {
        let says = |name: &str| e.get(name).filter(|text| !text.trim().is_empty()).map(Arc::from);
        match (e.of, e.name) {
            (Of::Place, "anchor") => self.floats = true,
            (Of::Place, "extent") => {
                self.size = pair(e, ["cx", "cy"]).map(|side| side.map(Length::from_smallest));
            }
            (Of::Place, "docPr") => self.description = says("descr").or_else(|| says("title")),
            (Of::Vml, _) => {
                let style = e.get("style").unwrap_or_default();
                let named = |wanted: &str| {
                    let mut all = style.split(';').filter_map(|part| part.split_once(':'));
                    all.find(|(name, _)| name.trim() == wanted).map(|(_, value)| value.trim())
                };
                let measure = |wanted: &str, side: usize| {
                    let value = named(wanted)?;
                    // One without a unit is in the group's own.
                    let is_own = value.ends_with(|c: char| c.is_ascii_digit() || c == '.');
                    let length = if is_own {
                        let (part, whole) = self.scale[side];
                        Length::from_smallest(decimal(value)?).scaled(part, whole).scaled(1, i64::from(PARTS))
                    } else {
                        number(value, 1)?
                    };
                    (length > Length::ZERO).then_some(length)
                };
                let size = [measure("width", 0), measure("height", 1)];
                if let [Some(width), Some(height)] = size {
                    self.size = size;
                    if e.name == "group" {
                        let of = e.get("coordsize").and_then(|size| size.split_once(','));
                        let of = of.map(|(x, y)| [x, y].map(|n| n.trim().parse().ok().filter(|n| *n > 0)));
                        let [across, down] = of.unwrap_or([None; 2]).map(|n: Option<i64>| n.unwrap_or(1000));
                        self.scale = [(width.smallest(), across), (height.smallest(), down)];
                    }
                }
                self.floats |= named("position") == Some("absolute");
                self.description = says("alt").or(self.description.take());
            }
            _ => {}
        }
    }

    pub(super) fn scale(&self) -> [(i64, i64); 2] {
        self.scale
    }

    /// What is in a group is measured by its own rule, until [`Drawing::end_group`].
    pub(super) fn group(&mut self, properties: &Node) {
        let Some(place) = properties.child_in(Of::Drawing, "xfrm") else { return };
        let sides = |name: &str| place.child(name).map_or([None; 2], |n| pair(n, ["cx", "cy"]));
        let (size, of) = (sides("ext"), sides("chExt"));
        for side in 0..2 {
            if let (Some(size), Some(of)) = (size[side], of[side]) {
                let (part, whole) = self.scale[side];
                let size = Length::from_smallest(size).scaled(part, whole).smallest();
                self.scale[side] = (size.max(1), of);
            }
        }
    }

    pub(super) fn end_group(&mut self, scale: [(i64, i64); 2]) {
        self.scale = scale;
    }

    /// Where a picture of today stands: a `pic:pic`.
    pub(super) fn picture(&self, node: &Node, text: &Text) -> Place {
        let Some(fill) = node.child("blipFill") else { return Place::default() };
        let mut place =
            fill.child_in(Of::Drawing, "blip").map(|blip| self.blip(blip, text)).unwrap_or_default();
        if let Some(crop) = fill.child_in(Of::Drawing, "srcRect") {
            place.crop =
                ["t", "r", "b", "l"].map(|name| crop.get(name).map_or(0, |text| part(text, 100_000)));
        }
        if let Some(form) = node.child("spPr").and_then(|n| n.child_in(Of::Drawing, "xfrm")) {
            place.is_turned = ["rot", "flipH", "flipV"]
                .iter()
                .any(|name| form.get(name).is_some_and(|v| !matches!(v.trim(), "0" | "false")));
            // In a group the drawing's size is that of the whole.
            let own = form.child_in(Of::Drawing, "ext").map_or([None; 2], |n| pair(n, ["cx", "cy"]));
            for side in 0..2 {
                let (part, whole) = self.scale[side];
                if let Some(own) = own[side].filter(|_| part != whole || self.size[side].is_none()) {
                    place.size[side] = Some(Length::from_smallest(own).scaled(part, whole));
                }
            }
        }
        place
    }

    /// The same of an `a:blip` by itself, with which a shape is filled.
    pub(super) fn blip(&self, blip: &Element, text: &Text) -> Place {
        // One that is a file elsewhere has no part.
        let part = blip.get_in(Of::Relation, "embed").and_then(|id| text.inside(id)).map(str::to_owned);
        Place { part, size: self.size, ..Place::default() }
    }

    /// The same of a `v:imagedata`.
    pub(super) fn old(&self, e: &Element, text: &Text) -> Place {
        let id = ["id", "pict"].iter().find_map(|name| e.get_in(Of::Relation, name));
        let id = id.or_else(|| e.get_in(Of::Office, "relid"));
        let crop = ["croptop", "cropright", "cropbottom", "cropleft"];
        Place {
            part: id.and_then(|id| text.inside(id)).map(str::to_owned),
            size: self.size,
            crop: crop.map(|name| e.get(name).map_or(0, |text| part(text, 1))),
            is_turned: false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parts() {
        assert_eq!(part("12.5%", 1), WHOLE / 8);
        assert_eq!(part("25000", 100_000), WHOLE / 4);
        assert_eq!(part("32768f", 1), WHOLE / 2);
        assert_eq!(part("-.25", 1), -WHOLE / 4);
        assert_eq!(part("x", 1), 0);
    }
}
