//! Pictures: a part for each, and where it stands in the text (ECMA-376 part 1, 20.2 and 20.4).

use std::collections::HashMap;
use std::sync::Arc;

use docmeleon_core::{Error, How, Length, Unit, What, divide};
use docmeleon_text::{PictureKind, PlacedPicture, Sides};

use super::properties::{attribute, put};
use super::{RELATIONS, Writer};

/// What a side is that nothing says anything of.
const USUAL: Length = Length::points(72);
/// No page is larger; a picture that nothing says the size of is made as small.
const PAGE: Length = Length::points(22 * 72);
/// No side may be longer in a file.
const LONGEST: Length = Length::from_smallest(27_273_042_316_900);
/// Dots of a picture that does not say how close they are.
const DOTS: u32 = 96;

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
        let [width, height] = self.sides(placed, natural_size(picture.kind, &picture.data));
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

    /// How wide and high a picture is where it stands: a file has to say both.
    fn sides(&mut self, placed: &PlacedPicture, natural: Option<[Length; 2]>) -> [Length; 2] {
        // Both sides are as much shorter as the longest has to be.
        let natural = natural.map(|sides| {
            let longest = sides[0].max(sides[1]);
            if longest <= PAGE {
                sides
            } else {
                sides.map(|side| side.scaled(PAGE.smallest(), longest.smallest()))
            }
        });
        let as_natural = |known: Length, of: usize| {
            let [width, height] = natural?;
            let (own, other) = if of == 0 { (width, height) } else { (height, width) };
            Some(known.scaled(other.smallest(), own.smallest().max(1)))
        };
        if natural.is_none() && (placed.width.is_none() || placed.height.is_none()) {
            self.lose(What::Picture, How::Approximated);
        }
        let sides = match (placed.width, placed.height) {
            (Some(width), Some(height)) => [width, height],
            (Some(width), None) => [width, as_natural(width, 0).unwrap_or(width)],
            (None, Some(height)) => [as_natural(height, 1).unwrap_or(height), height],
            (None, None) => natural.unwrap_or([USUAL; 2]),
        };
        sides.map(|side| side.clamp(Length::twips(1), LONGEST))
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

/// How wide and high a picture is by itself, where its file says so in a way that is easily found.
fn natural_size(kind: PictureKind, data: &[u8]) -> Option<[Length; 2]> {
    let two = |at: usize| Some([*data.get(at)?, *data.get(at + 1)?]);
    let four = |at: usize| Some([*data.get(at)?, *data.get(at + 1)?, *data.get(at + 2)?, *data.get(at + 3)?]);
    let of = |size: [u32; 2], per_inch: [u32; 2]| {
        let side = |k: usize| {
            let per_inch = if (10..=10_000).contains(&per_inch[k]) { per_inch[k] } else { DOTS };
            Length::new(size[k].into(), Unit::per_inch(per_inch))
        };
        (size[0] > 0 && size[1] > 0).then(|| [side(0), side(1)])
    };
    let of_metre = |n: u32| divide(i128::from(n) * 254, 10_000) as u32;
    match kind {
        PictureKind::Png => {
            let big = |at| four(at).map(u32::from_be_bytes);
            let mut per_inch = [DOTS; 2];
            let mut at = 8;
            while let (Some(len), Some(name)) = (big(at), four(at + 4)) {
                match &name {
                    b"pHYs" if data.get(at + 16) == Some(&1) => {
                        per_inch = [of_metre(big(at + 8)?), of_metre(big(at + 12)?)];
                    }
                    b"IDAT" => break,
                    _ => {}
                }
                at = at.saturating_add(12).saturating_add(len as usize);
            }
            of([big(16)?, big(20)?], per_inch)
        }
        PictureKind::Jpeg => {
            let big = |at| two(at).map(|bytes| u32::from(u16::from_be_bytes(bytes)));
            let mut per_inch = [DOTS; 2];
            let mut at = 2;
            while let Some([0xff, mark]) = two(at) {
                match mark {
                    0xc0..=0xc3 | 0xc5..=0xc7 | 0xc9..=0xcb | 0xcd..=0xcf => {
                        return of([big(at + 7)?, big(at + 5)?], per_inch);
                    }
                    0xe0 if data.get(at + 4..at + 8) == Some(b"JFIF") => {
                        let dots = [big(at + 12)?, big(at + 14)?];
                        match data.get(at + 11) {
                            Some(1) => per_inch = dots,
                            Some(2) => per_inch = dots.map(|n| of_metre(100 * n)),
                            _ => {}
                        }
                    }
                    _ => {}
                }
                at += 2 + big(at + 2)?.max(2) as usize;
            }
            None
        }
        PictureKind::Gif => {
            let small = |at| two(at).map(|bytes| u32::from(u16::from_le_bytes(bytes)));
            of([small(6)?, small(8)?], [DOTS; 2])
        }
        PictureKind::Dib => {
            let small = |at| four(at).map(|bytes| i32::from_le_bytes(bytes).unsigned_abs());
            if small(0)? < 40 {
                return None;
            }
            of([small(4)?, small(8)?], [of_metre(small(24)?), of_metre(small(28)?)])
        }
        PictureKind::Emf => {
            // Its frame, in hundredths of a millimetre.
            let side = |at| four(at).map(|bytes| i64::from(i32::from_le_bytes(bytes)));
            let sides = [side(32)? - side(24)?, side(36)? - side(28)?];
            let is_some = sides.iter().all(|side| (1..10_000_000).contains(side));
            is_some.then(|| sides.map(|side| Length::new(side, Unit::per_inch(2540))))
        }
        PictureKind::Pict => {
            let side = |at| two(at).map(|bytes| i64::from(i16::from_be_bytes(bytes)));
            let sides = [side(8)? - side(4)?, side(6)? - side(2)?];
            sides.iter().all(|side| *side > 0).then(|| sides.map(Length::points))
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn natural_sizes() {
        let inches =
            |width: i64, height: i64| Some([Length::points(72 * width), Length::points(72 * height)]);
        let mut png = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR".to_vec();
        png.extend([0, 0, 0, 192, 0, 0, 0, 96, 8, 2, 0, 0, 0, 0, 0, 0, 0]);
        assert_eq!(natural_size(PictureKind::Png, &png), inches(2, 1));
        png.extend(b"\0\0\0\x09pHYs\0\0\x1e\xc3\0\0\x1e\xc3\x01\0\0\0\0");
        assert_eq!(natural_size(PictureKind::Png, &png).unwrap()[1].in_units(Unit::POINT), 35);
        let jpeg =
            b"\xff\xd8\xff\xe0\0\x10JFIF\0\x01\x02\x01\0\x48\0\x48\0\0\xff\xc0\0\x11\x08\0\x48\0\x90\x03";
        assert_eq!(natural_size(PictureKind::Jpeg, jpeg), inches(2, 1));
        assert_eq!(natural_size(PictureKind::Gif, b"GIF89a\xc0\0\x60\0"), inches(2, 1));
        let pict = [0, 0, 0, 0, 0, 0, 0, 72, 0, 144];
        assert_eq!(natural_size(PictureKind::Pict, &pict), inches(2, 1));
        for len in 0..png.len() {
            natural_size(PictureKind::Png, &png[..len]);
        }
    }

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
