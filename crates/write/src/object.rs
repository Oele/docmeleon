//! Pictures and objects of other programs. Each is a paragraph of its own: a header of 40 bytes, and what it is.

use std::borrow::Cow;

use docmeleon_core::{Budget, Error, Length, Unit};
use docmeleon_packing::bitmap::Bitmap;
use docmeleon_packing::ole1::{self, Shown};
use docmeleon_text::PictureKind;

const HEAD: usize = 40;
/// What the first word says: a metafile in one of Windows' eight ways to measure, a bitmap, or an object.
const METAFILE: u16 = 0x88;
const BITMAP: u16 = 0xe3;
const OBJECT: u16 = 0xe4;
/// A picture that is as large as it was at first has this scale.
const AS_IT_WAS: u32 = 1000;
/// A dot of a bitmap that says no size, as Windows takes it.
const DOT: Unit = Unit::per_inch(96);
/// What Windows measures metafiles in.
const HUNDREDTH_MM: Unit = Unit::per_inch(2540);

/// A picture as a document has it.
pub(crate) struct Image<'a> {
    pub kind: PictureKind,
    pub data: Cow<'a, [u8]>,
    /// How wide and high it is, if that is said.
    pub size: [Option<Length>; 2],
}

/// What was found of a picture.
pub(crate) struct Found<'a> {
    /// How far it is from the left edge of its paragraph.
    pub left: Length,
    /// What it shows, if that is stored.
    pub image: Option<Image<'a>>,
    /// It is an object of another program, of which only what it shows is kept.
    pub is_object: bool,
}

fn word(data: &[u8], at: usize) -> u16 {
    data.get(at..at + 2).map_or(0, |b| u16::from_le_bytes([b[0], b[1]]))
}

/// Whether a paragraph that is said to be a picture is one. Files that other programs made say so of some of their text.
pub(crate) fn is_picture(data: &[u8]) -> bool {
    data.get(..HEAD).is_some_and(|head| head.contains(&0))
}

/// Takes the picture in the bytes of a paragraph; none if they are too few.
pub(crate) fn find<'a>(data: &'a [u8], budget: &mut Budget) -> Result<Option<Found<'a>>, Error> {
    let Some((head, _)) = data.split_at_checked(HEAD) else { return Ok(None) };
    let start = usize::from(word(head, 30)).max(HEAD).min(data.len());
    let rest = &data[start..];
    let long = |at: usize| usize::from(word(head, at)) | usize::from(word(head, at + 2)) << 16;
    let rest = &rest[..long(if word(head, 0) == OBJECT { 16 } else { 32 }).min(rest.len())];
    // The size as it was, which some files say in another place, and then its scale.
    let twips = [word(head, 10), word(head, 12)].map(|n| (n > 0).then_some(Length::twips(n.into())));
    let dots = |bitmap: &Bitmap<'_>| [bitmap.width, bitmap.height].map(|n| Length::new(n.into(), DOT));
    let scaled = |size: [Option<Length>; 2]| {
        let scales = [word(head, 36), word(head, 38)].map(u32::from);
        [0, 1].map(|side| {
            let scale = Some(scales[side]).filter(|&scale| scale > 0).unwrap_or(AS_IT_WAS);
            let size = size[side]?.smallest() * i64::from(scale) / i64::from(AS_IT_WAS);
            Some(Length::from_smallest(size))
        })
    };
    let mut is_object = false;
    let image = match word(head, 0) {
        BITMAP => match Bitmap::of(&head[16..30], rest) {
            Some(bitmap) => {
                budget.memory(bitmap.dib_len())?;
                let [width, height] = dots(&bitmap);
                let size = [twips[0].or(Some(width)), twips[1].or(Some(height))];
                Some(Image { kind: PictureKind::Dib, data: Cow::Owned(bitmap.to_dib()), size: scaled(size) })
            }
            None => None,
        },
        OBJECT => {
            let object = ole1::object(rest).unwrap_or_default();
            is_object = word(head, 6) != 1;
            let mut found = match object.shown {
                Some(shown) => shown_as(&shown, budget)?,
                None => None,
            };
            // Paintbrush has no other picture of its bitmaps than the file itself.
            if let (None, Some(native)) = (&found, object.native) {
                found = file(native);
            }
            found.map(|image| {
                let size = [twips[0].or(image.size[0]), twips[1].or(image.size[1])];
                Image { size: scaled(size), ..image }
            })
        }
        kind if (1..=8).contains(&(kind & !0x80)) && !rest.is_empty() => {
            let said = [word(head, 2), word(head, 4)];
            let said = said.map(|n| (n > 0).then_some(Length::new(n.into(), HUNDREDTH_MM)));
            let size = scaled([twips[0].or(said[0]), twips[1].or(said[1])]);
            Some(Image { kind: PictureKind::Wmf, data: Cow::Borrowed(rest), size })
        }
        _ => None,
    };
    let left = Length::twips(i64::from(word(head, 8) as i16));
    Ok(Some(Found { left, image, is_object }))
}

/// What an object shows, as a picture that a document can have.
fn shown_as<'a>(shown: &Shown<'a>, budget: &mut Budget) -> Result<Option<Image<'a>>, Error> {
    let side = |n: i32| {
        let n = i64::from(n.unsigned_abs());
        (1..100_000).contains(&n).then(|| Length::new(n, HUNDREDTH_MM))
    };
    let size = [side(shown.width), side(shown.height)];
    Ok(match shown.kind {
        // Its data starts with how it is measured.
        b"METAFILEPICT" if shown.data.len() > 8 => {
            Some(Image { kind: PictureKind::Wmf, data: Cow::Borrowed(&shown.data[8..]), size })
        }
        b"DIB" if shown.data.len() > 40 => {
            Some(Image { kind: PictureKind::Dib, data: Cow::Borrowed(shown.data), size })
        }
        b"BITMAP" => match shown.data.split_at_checked(14) {
            Some((head, rows)) => match Bitmap::of(head, rows) {
                Some(bitmap) => {
                    budget.memory(bitmap.dib_len())?;
                    Some(Image { kind: PictureKind::Dib, data: Cow::Owned(bitmap.to_dib()), size })
                }
                None => None,
            },
            None => None,
        },
        _ => None,
    })
}

/// The bitmap in a file of Windows, without the 14 bytes that such a file has before it.
fn file(data: &[u8]) -> Option<Image<'_>> {
    let data = data.strip_prefix(b"BM")?.get(12..).filter(|data| data.len() > 40)?;
    // Those of OS/2 have a header of 12 bytes, in words.
    let sides = match word(data, 0) {
        12 => [word(data, 4), word(data, 6)],
        40 => [word(data, 4), word(data, 8)],
        _ => return None,
    };
    let size = sides.map(|n| (n > 0).then_some(Length::new(n.into(), DOT)));
    Some(Image { kind: PictureKind::Dib, data: Cow::Borrowed(data), size })
}

/// The bytes of a paragraph with a picture, if Write can have it, and whether that is an object, which only the Write of Windows 3.1
/// knows.
pub(crate) fn paragraph(kind: PictureKind, data: &[u8], size: [Length; 2]) -> Option<(Vec<u8>, bool)> {
    let twips = size.map(|side| side.in_units(Unit::TWIP).clamp(1, i16::MAX.into()) as u16);
    let hundredths = size.map(|side| side.in_units(HUNDREDTH_MM).clamp(1, i16::MAX.into()) as u16);
    let mut words = [0u16; HEAD / 2];
    [words[5], words[6]] = twips;
    words[15] = HEAD as u16;
    [words[18], words[19]] = [AS_IT_WAS as u16; 2];
    let object;
    let (data, len_at) = match kind {
        PictureKind::Wmf if !data.is_empty() => {
            [words[0], words[1], words[2]] = [METAFILE, hundredths[0], hundredths[1]];
            (data, 16)
        }
        PictureKind::Dib if data.len() > HEAD => {
            [words[0], words[3]] = [OBJECT, 1];
            let [width, height] = hundredths.map(i32::from);
            object = ole1::picture(&Shown { kind: b"DIB", width, height: -height, data });
            (&object[..], 8)
        }
        _ => return None,
    };
    let len = u32::try_from(data.len()).ok()?;
    [words[len_at], words[len_at + 1]] = [len as u16, (len >> 16) as u16];
    let mut out: Vec<u8> = words.into_iter().flat_map(u16::to_le_bytes).collect();
    out.extend_from_slice(data);
    Some((out, len_at == 8))
}

/// How large a picture is that nothing says a size of: as many dots as it has, or two inches.
pub(crate) fn natural_size(kind: PictureKind, data: &[u8]) -> [Length; 2] {
    let small = |at: usize| u32::from(word(data, at)) | u32::from(word(data, at + 2)) << 16;
    match kind {
        PictureKind::Dib if small(0) >= 40 => {
            [4, 8].map(|at| Length::new((small(at) as i32).unsigned_abs().max(1).into(), DOT))
        }
        _ => [Length::points(144); 2],
    }
}
