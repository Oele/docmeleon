//! What pictures and objects of other programs show, in the ways that Works for Windows keeps them. Objects are described in
//! Microsoft's [MS-OLEDS]: 2.2 for those of Works 2, and 2.3 for later ones.

use std::sync::Arc;

use docmeleon_core::{Budget, Error, Length, Unit};
use docmeleon_packing::bitmap::Bitmap;
use docmeleon_packing::charset;
use docmeleon_packing::ole::Ole;
use docmeleon_packing::ole1::{self, Shown};
use docmeleon_text::PictureKind;

use crate::little::{long, word};

/// What Windows measures metafiles in.
const HUNDREDTH_MM: Unit = Unit::per_inch(2540);
/// How many streams with what it looks like an object can have here. All that were seen have two at most.
const MOST_SHOWN: usize = 4;

/// What something shows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Image {
    pub kind: PictureKind,
    pub data: Arc<[u8]>,
    /// How wide and how high it is, if that is said.
    pub size: [Option<Length>; 2],
    /// It is what another program shows of its own document, and no picture by itself.
    pub is_shown: bool,
}

fn image(
    kind: PictureKind,
    data: &[u8],
    size: [Option<Length>; 2],
    budget: &mut Budget,
) -> Result<Option<Image>, Error> {
    budget.memory(data.len())?;
    budget.work(data.len() / 16)?;
    Ok(Some(Image { kind, data: data.into(), size, is_shown: false }))
}

fn sides(size: [i64; 2]) -> [Option<Length>; 2] {
    size.map(|n| (1..100_000).contains(&n.abs()).then(|| Length::new(n.abs(), HUNDREDTH_MM)))
}

/// A metafile that has before it how it is measured: a word, its two sides, and a word that says nothing.
pub(crate) fn metafile(data: &[u8], budget: &mut Budget) -> Result<Option<Image>, Error> {
    let side = |at: usize| word(data, at).map_or(0, |n| i64::from(n as i16));
    // The kinds 7 and 8 say how large it is; the first of the metafile says that it is one.
    plain_metafile(data.get(8..).unwrap_or_default(), sides([side(2), side(4)]), budget)
}

/// A metafile without anything before it, or none if it is not one.
pub(crate) fn plain_metafile(
    data: &[u8],
    size: [Option<Length>; 2],
    budget: &mut Budget,
) -> Result<Option<Image>, Error> {
    match word(data, 0) == Some(1) && word(data, 2) == Some(9) {
        true => image(PictureKind::Wmf, data, size, budget),
        false => Ok(None),
    }
}

/// What an object of Works 2 shows, and whether it is one: a picture that was only pasted is not.
pub(crate) fn old_object(data: &[u8], budget: &mut Budget) -> Result<Option<Image>, Error> {
    let Some(object) = ole1::object(data) else { return Ok(None) };
    let shown = match object.shown {
        Some(shown) => shown_as(&shown, budget)?,
        None => None,
    };
    match (shown, object.native) {
        (None, Some(native)) => own(native, budget),
        (shown, _) => Ok(shown),
    }
}

fn shown_as(shown: &Shown<'_>, budget: &mut Budget) -> Result<Option<Image>, Error> {
    let size = sides([shown.width.into(), shown.height.into()]);
    match shown.kind {
        b"METAFILEPICT" if shown.data.len() > 8 => image(PictureKind::Wmf, &shown.data[8..], size, budget),
        b"DIB" if shown.data.len() > 40 => image(PictureKind::Dib, shown.data, size, budget),
        b"BITMAP" => match shown.data.split_at_checked(14).map(|(head, rows)| Bitmap::of(head, rows)) {
            Some(Some(bitmap)) => {
                budget.memory(bitmap.dib_len())?;
                image(PictureKind::Dib, &bitmap.to_dib(), size, budget)
            }
            _ => Ok(None),
        },
        _ => Ok(None),
    }
}

/// The data of a program itself, if that is a picture: Microsoft Draw has a metafile, and Paintbrush the file of a bitmap.
fn own(data: &[u8], budget: &mut Budget) -> Result<Option<Image>, Error> {
    // Without the 14 bytes that such a file has before it.
    match data.strip_prefix(b"BM").and_then(|data| data.get(12..)) {
        Some(data) if matches!(long(data, 0), Some(12 | 40)) => {
            image(PictureKind::Dib, data, [None; 2], budget)
        }
        _ => metafile(data, budget),
    }
}

/// What an object in the storage with this name shows.
pub(crate) fn object(ole: &Ole<'_>, storage: &str, budget: &mut Budget) -> Result<Option<Image>, Error> {
    // To look for a stream by its name takes longer the more there are.
    budget.work(100 * ole.names().count())?;
    let mut best: Option<Image> = None;
    for number in 0..MOST_SHOWN {
        let Some(stream) = ole.stream(&format!("{storage}/\u{2}OlePres{number:03}"), budget)? else { break };
        // One is for the screen and one for the printer, or one is empty: that with the most in it shows the most.
        if let Some(image) = presentation(&stream.data, budget)?
            && best.as_ref().is_none_or(|best| best.data.len() < image.data.len())
        {
            best = Some(Image { is_shown: true, ..image });
        }
    }
    if best.is_none()
        && let Some(stream) = ole.stream(&format!("{storage}/\u{1}Ole10Native"), budget)?
    {
        best = own(stream.data.get(4..).unwrap_or_default(), budget)?;
    }
    if best.is_none()
        && let Some(stream) = ole.stream(&format!("{storage}/CONTENTS"), budget)?
    {
        best = contents(&stream.data, budget)?;
    }
    Ok(best)
}

/// Words that are drawn as a picture in Works 5 and later: the text, and the name of the font.
pub(crate) fn words(
    ole: &Ole<'_>,
    storage: &str,
    budget: &mut Budget,
) -> Result<Option<(String, String)>, Error> {
    budget.work(100 * ole.names().count())?;
    let Some(stream) = ole.stream(&format!("{storage}/UWAOleObjData"), budget)? else { return Ok(None) };
    // Each has its length first. What comes after them says how it is drawn.
    let counted = |data: &[u8]| -> Option<(String, usize)> {
        let len = usize::from(word(data, 0)?);
        Some((charset::decode(charset::WINDOWS_WEST, data.get(2..2 + len)?).into_owned(), 2 + len))
    };
    budget.memory(3 * stream.data.len())?;
    let after = stream.data.strip_prefix(b"\x08\0WordArt \x02").unwrap_or_default();
    Ok(counted(after).and_then(|(text, len)| Some((text, counted(&after[len..])?.0))))
}

/// The picture that an object is, in Works 5 and later: a metafile with the 22 bytes before it that programs exchange them with,
/// or a JPEG or a newer metafile with 36 bytes before it. Both say a size, but the one of metafiles is not to be trusted.
fn contents(data: &[u8], budget: &mut Budget) -> Result<Option<Image>, Error> {
    if data.starts_with(&[0xd7, 0xcd, 0xc6, 0x9a]) {
        return plain_metafile(data.get(22..).unwrap_or_default(), [None; 2], budget);
    }
    match data.get(36..) {
        Some(data) if data.starts_with(&[0xff, 0xd8, 0xff]) => {
            image(PictureKind::Jpeg, data, [None; 2], budget)
        }
        Some(data) if long(data, 0) == Some(1) && data.get(40..44) == Some(b" EMF") => {
            image(PictureKind::Emf, data, [None; 2], budget)
        }
        _ => Ok(None),
    }
}

/// The picture in a stream that says what an object looks like.
fn presentation(data: &[u8], budget: &mut Budget) -> Result<Option<Image>, Error> {
    const METAFILE: u32 = 3;
    const DIB: u32 = 8;
    const NEW_METAFILE: u32 = 14;
    let long = |at: usize| long(data, at);
    let (Some(0xffff_fffe..), Some(kind)) = (long(0), long(4)) else { return Ok(None) };
    // What it was made for has its own length in it.
    let device = long(8).unwrap_or(0).max(4) as usize;
    let Some(at) = device.checked_add(8 + 16).filter(|at| *at < data.len()) else { return Ok(None) };
    let side = |at: usize| long(at).map_or(0, |n| i64::from(n as i32));
    let size = sides([side(at), side(at + 4)]);
    let len = long(at + 8).unwrap_or(0) as usize;
    let data = data.get(at + 12..).unwrap_or_default();
    let data = &data[..len.min(data.len())];
    // A metafile with nothing in it is its header and its last record.
    match kind {
        METAFILE if data.len() > 24 => image(PictureKind::Wmf, data, size, budget),
        DIB if data.len() > 40 => image(PictureKind::Dib, data, size, budget),
        NEW_METAFILE if data.len() > 88 => image(PictureKind::Emf, data, size, budget),
        _ => Ok(None),
    }
}

#[cfg(test)]
mod tests {
    use docmeleon_core::Limits;

    use super::*;

    #[test]
    fn what_an_object_looks_like() {
        let limits = Limits::default();
        let mut budget = Budget::new(&limits);
        let data = [7; 30];
        let longs = |numbers: &[u32]| -> Vec<u8> { numbers.iter().flat_map(|n| n.to_le_bytes()).collect() };
        let stream = [longs(&[!0, 3, 4, 1, !0, 0, 0, 2540, 5080, 30]), data.to_vec()].concat();
        let found = presentation(&stream, &mut budget).unwrap().unwrap();
        assert_eq!((found.kind, &found.data[..]), (PictureKind::Wmf, &data[..]));
        assert_eq!(found.size, [Some(Length::points(72)), Some(Length::points(144))]);
        // With what it was made for before it.
        let stream = [longs(&[!0, 3, 8, 99, 1, !0, 0, 0, 2540, 5080, 30]), data.to_vec()].concat();
        assert_eq!(presentation(&stream, &mut budget).unwrap(), Some(found));
        for bad in [&stream[..20], &[0; 60], &longs(&[!0, 3, !0, 1])] {
            assert_eq!(presentation(bad, &mut budget).unwrap(), None);
        }
    }

    #[test]
    fn a_metafile_with_its_size() {
        let limits = Limits::default();
        let mut budget = Budget::new(&limits);
        let data = [8, 0, 0xec, 9, 0xec, 9, 0, 0, 1, 0, 9, 0, 0, 3];
        let found = metafile(&data, &mut budget).unwrap().unwrap();
        assert_eq!((&found.data[..], found.size), (&data[8..], [Some(Length::points(72)); 2]));
        assert_eq!(metafile(&data[..12], &mut budget).unwrap().unwrap().data.len(), 4);
        assert_eq!(metafile(&data[..11], &mut budget).unwrap(), None);
    }
}
