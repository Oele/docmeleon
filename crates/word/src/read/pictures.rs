//! Pictures: of which kind their bytes are, and how much of them shows.

use docmeleon_core::Length;
use docmeleon_text::{PictureId, PictureKind, PlacedPicture, Sides};

/// What kind of picture bytes are, and where it starts as the model has it.
pub fn picture_of(data: &[u8]) -> Option<(PictureKind, usize)> {
    let at = |at: usize, bytes: &[u8]| data.get(at..).is_some_and(|rest| rest.starts_with(bytes));
    let begins = |bytes: &[u8]| data.starts_with(bytes);
    let is_pict = |from: usize| at(from + 10, &[0, 0x11, 2, 0xff]) || at(from + 10, &[0x11, 1]);
    Some(match () {
        () if begins(b"\x89PNG") => (PictureKind::Png, 0),
        () if begins(&[0xff, 0xd8, 0xff]) => (PictureKind::Jpeg, 0),
        () if begins(b"GIF8") => (PictureKind::Gif, 0),
        () if begins(b"II*\0") || begins(b"MM\0*") => (PictureKind::Tiff, 0),
        () if begins(b"BM") && data.len() > 14 + 12 => (PictureKind::Dib, 14),
        () if begins(&[1, 0, 0, 0]) && at(40, b" EMF") => (PictureKind::Emf, 0),
        () if begins(&[0xd7, 0xcd, 0xc6, 0x9a]) && data.len() > 22 => (PictureKind::Wmf, 22),
        () if begins(&[1, 0, 9, 0]) || begins(&[2, 0, 9, 0]) => (PictureKind::Wmf, 0),
        () if is_pict(512) => (PictureKind::Pict, 512),
        () if is_pict(0) => (PictureKind::Pict, 0),
        () => return None,
    })
}

/// A picture of this size where it stands. `crop` is what is cut off above, at the right, below and at the left, of which `whole` is
/// all of the picture.
pub fn placed(
    id: PictureId,
    [width, height]: [Option<Length>; 2],
    crop: [i64; 4],
    whole: i64,
) -> PlacedPicture {
    let [top, right, bottom, left] = crop;
    // What is cut off is a part of all of it, and of that the size here is what is left.
    let cut = |shown: Option<Length>, ends: [i64; 2]| {
        let rest = whole - ends[0] - ends[1];
        let is_some = rest > whole / 1000 && ends.iter().all(|end| end.abs() < 100 * whole);
        ends.map(|end| match shown {
            Some(shown) if is_some => shown.scaled(end, rest),
            _ => Length::ZERO,
        })
    };
    let ([left, right], [top, bottom]) = (cut(width, [left, right]), cut(height, [top, bottom]));
    PlacedPicture { width, height, crop: Sides { top, right, bottom, left }, ..PlacedPicture::new(id) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_cut_off() {
        let size = [Some(Length::points(30)), None];
        let crop = |crop: [i64; 4]| placed(PictureId(0), size, crop, 100).crop;
        // A quarter is gone at the left, so that all of it is 40 points wide.
        let quarter = Sides { left: Length::points(10), ..Sides::default() };
        assert_eq!(crop([50, 0, 0, 25]), quarter);
        assert_eq!(crop([0, 50, 0, 50]), Sides::default());
    }

    #[test]
    fn kinds() {
        assert_eq!(picture_of(b"GIF89a"), Some((PictureKind::Gif, 0)));
        let mut pict = vec![0; 600];
        pict[522..526].copy_from_slice(&[0, 0x11, 2, 0xff]);
        assert_eq!(picture_of(&pict), Some((PictureKind::Pict, 512)));
        assert_eq!(picture_of(b""), None);
    }
}
