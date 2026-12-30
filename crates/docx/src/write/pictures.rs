//! Pictures: a part for each, and where it stands in the text (ECMA-376 part 1, 20.2 and 20.4).

use std::collections::HashMap;
use std::sync::Arc;

use docmeleon_core::{Error, How, Length, Unit, What, divide};
use docmeleon_text::{PictureKind, PlacedPicture, Sides};
use docmeleon_word::write::pictures::sides;

use super::properties::{attribute, put};
use super::{RELATIONS, Writer};

/// No side may be longer in a file.
const LONGEST: Length = Length::from_smallest(27_273_042_316_900);
/// The files of the pictures in a document, each once.
#[derive(Debug, Default)]
pub(super) struct Media {
    files: Vec<(String, Arc<[u8]>)>,
    /// By the numbers that the pictures have in the document.
    known: HashMap<u32, usize>,
    /// The kinds that there are, by the endings of their names.
    types: Vec<(&'static str, &'static str)>,
    /// How many times one is shown.
    count: usize,
}

impl Media {
    /// The endings of the names, each with its type.
    pub(super) fn types(&self) -> impl Iterator<Item = (&'static str, &'static str)> {
        self.types.iter().copied()
    }

    pub(super) fn files(&self) -> impl Iterator<Item = (&str, &[u8])> {
        self.files.iter().map(|(name, data)| (&name[..], &data[..]))
    }
}

/// The ending of a name and the type of a kind of picture.
fn type_of(kind: PictureKind) -> Option<(&'static str, &'static str)> {
    Some(match kind {
        PictureKind::Png => ("png", "image/png"),
        PictureKind::Jpeg => ("jpeg", "image/jpeg"),
        PictureKind::Gif => ("gif", "image/gif"),
        PictureKind::Tiff => ("tiff", "image/tiff"),
        PictureKind::Svg => ("svg", "image/svg+xml"),
        PictureKind::Dib => ("bmp", "image/bmp"),
        PictureKind::Wmf => ("wmf", "image/x-wmf"),
        PictureKind::Emf => ("emf", "image/x-emf"),
        PictureKind::Pict => ("pict", "image/x-pict"),
        PictureKind::Wpg => ("wpg", "image/x-wpg"),
        PictureKind::Ilbm => ("iff", "image/x-ilbm"),
        _ => return None,
    })
}

impl Writer<'_> {
    /// The drawing of a picture where it stands; none if there is no such picture.
    pub(super) fn picture(&mut self, placed: &PlacedPicture) -> Result<Option<String>, Error> {
        let picture = self.document.pictures.get(placed.picture.0 as usize);
        let Some((picture, kind)) = picture.and_then(|picture| Some((picture, type_of(picture.kind)?)))
        else {
            self.lose(What::Picture, How::Dropped);
            return Ok(None);
        };
        let (sides, is_made_up) = sides(placed, picture);
        if is_made_up {
            self.lose(What::Picture, How::Approximated);
        }
        let [width, height] = sides.map(|side| side.clamp(Length::twips(1), LONGEST));
        let known = self.media.known.get(&placed.picture.0).copied();
        let file = match known {
            Some(file) => file,
            None => {
                let before = before(picture.kind, &picture.data, [width, height]);
                let data = if before.is_empty() {
                    picture.data.clone()
                } else {
                    self.budget.memory(before.len() + picture.data.len())?;
                    [&before[..], &picture.data].concat().into()
                };
                self.budget.work(data.len())?;
                let name = format!("word/media/image{}.{}", self.media.files.len() + 1, kind.0);
                self.media.files.push((name, data));
                if !self.media.types.contains(&kind) {
                    self.media.types.push(kind);
                }
                self.media.known.insert(placed.picture.0, self.media.files.len() - 1);
                self.media.files.len() - 1
            }
        };
        let name = self.media.files[file].0.trim_start_matches("word/");
        let id = self.part.relations.add(&format!("{RELATIONS}image"), name, false);
        self.media.count += 1;
        let n = self.media.count;

        let Sides { top, right, bottom, left } = placed.crop;
        // What is cut off at each side, in thousandths of a percent of all of it.
        let part = |cut: Length, shown: Length, ends: [Length; 2]| {
            let whole = shown + ends[0] + ends[1];
            if whole <= Length::ZERO {
                return 0;
            }
            divide(i128::from(cut.smallest()) * 100_000, i128::from(whole.smallest()))
        };
        let mut crops = String::new();
        for (side, cut, shown, ends) in [
            ("l", left, width, [left, right]),
            ("t", top, height, [top, bottom]),
            ("r", right, width, [left, right]),
            ("b", bottom, height, [top, bottom]),
        ] {
            let part = part(cut, shown, ends);
            if part != 0 {
                put!(crops, " {side}=\"{part}\"");
            }
        }
        if !crops.is_empty() {
            crops = format!("<a:srcRect{crops}/>");
        }
        let mut about = String::new();
        if let Some(description) = &placed.description {
            attribute(&mut about, "descr", description);
        }
        let mut blip = format!("<a:blip r:embed=\"{id}\"/>");
        if picture.kind == PictureKind::Svg {
            // Word 2016 brought these, in a place of their own.
            blip = format!(
                "<a:blip r:embed=\"{id}\"><a:extLst><a:ext uri=\"{{96DAC541-7B7A-43D3-8B79-37D633B846F1}}\">\
                 <asvg:svgBlip xmlns:asvg=\"http://schemas.microsoft.com/office/drawing/2016/SVG/main\" \
                 r:embed=\"{id}\"/></a:ext></a:extLst></a:blip>"
            );
        }
        let size = format!("cx=\"{}\" cy=\"{}\"", width.smallest(), height.smallest());
        Ok(Some(format!(
            "<w:drawing><wp:inline distT=\"0\" distB=\"0\" distL=\"0\" distR=\"0\"><wp:extent {size}/>\
             <wp:docPr id=\"{n}\" name=\"Picture {n}\"{about}/><wp:cNvGraphicFramePr>\
             <a:graphicFrameLocks noChangeAspect=\"1\"/></wp:cNvGraphicFramePr><a:graphic>\
             <a:graphicData uri=\"http://schemas.openxmlformats.org/drawingml/2006/picture\"><pic:pic><pic:nvPicPr>\
             <pic:cNvPr id=\"{n}\" name=\"Picture {n}\"/><pic:cNvPicPr/></pic:nvPicPr><pic:blipFill>{blip}{crops}\
             <a:stretch><a:fillRect/></a:stretch></pic:blipFill><pic:spPr><a:xfrm><a:off x=\"0\" y=\"0\"/>\
             <a:ext {size}/></a:xfrm><a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom></pic:spPr></pic:pic>\
             </a:graphicData></a:graphic></wp:inline></w:drawing>"
        )))
    }
}

/// What comes before the bytes that a document has of a picture, to make a file of them.
fn before(kind: PictureKind, data: &[u8], size: [Length; 2]) -> Vec<u8> {
    let u16_at = |at: usize| data.get(at..at + 2).map_or(0, |b| u32::from(u16::from_le_bytes([b[0], b[1]])));
    let u32_at = |at: usize| u16_at(at) | u16_at(at + 2) << 16;
    match kind {
        PictureKind::Dib => {
            // Where the dots begin: after the header, the masks and the colours.
            let header = u32_at(0);
            let is_old = header == 12;
            let bits = u16_at(if is_old { 10 } else { 14 });
            let masks = if header == 40 && u32_at(16) == 3 { 12 } else { 0 };
            let all = if bits <= 8 { 1 << bits } else { 0 };
            let colors = if is_old { all } else { Some(u32_at(32)).filter(|n| *n != 0).unwrap_or(all) };
            let each = if is_old { 3 } else { 4 };
            let from = 14u32.saturating_add(header).saturating_add(masks);
            let from = from.saturating_add(colors.saturating_mul(each));
            let len = u32::try_from(data.len() + 14).unwrap_or(u32::MAX);
            [&b"BM"[..], &len.to_le_bytes(), &[0; 4], &from.to_le_bytes()].concat()
        }
        PictureKind::Wmf => {
            // How large it is, in as many parts of an inch as fit in 16 bits.
            let largest = size[0].max(size[1]);
            let per_inch = (1u32..=1440).rev().find(|n| largest.in_units(Unit::per_inch(*n)) < 0x7fff);
            let per_inch = per_inch.unwrap_or(1);
            let [width, height] =
                size.map(|side| side.in_units(Unit::per_inch(per_inch)).clamp(1, 0x7fff) as u16);
            let mut words = vec![0xcdd7, 0x9ac6, 0, 0, 0, width, height, per_inch as u16, 0, 0];
            words.push(words.iter().fold(0, |sum, word| sum ^ word));
            words.into_iter().flat_map(u16::to_le_bytes).collect()
        }
        _ => Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use docmeleon_word::write::pictures::USUAL;

    use super::*;

    #[test]
    fn heads_of_files() {
        let mut dib = [&40u32.to_le_bytes()[..], &[1, 0, 0, 0, 1, 0, 0, 0, 1, 0, 8, 0]].concat();
        dib.resize(40, 0);
        let head = before(PictureKind::Dib, &dib, [USUAL; 2]);
        assert_eq!((&head[..2], head.len(), head[10..14].to_vec()), (&b"BM"[..], 14, vec![0x36, 4, 0, 0]));
        let head = before(PictureKind::Wmf, &[1, 0, 9, 0], [USUAL, USUAL + USUAL]);
        assert_eq!(head.len(), 22);
        assert_eq!(head[..4], [0xd7, 0xcd, 0xc6, 0x9a]);
        assert_eq!((head[10..14].to_vec(), head[14..16].to_vec()), (vec![0xa0, 5, 0x40, 11], vec![0xa0, 5]));
    }
}
