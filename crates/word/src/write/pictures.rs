//! How large pictures are where they stand: a file has to say it.

use docmeleon_core::Length;
use docmeleon_text::{Picture, PlacedPicture};

/// What a side is that nothing says anything of.
pub const USUAL: Length = Length::points(72);
/// No page is larger; a picture that nothing says the size of is made as small.
const PAGE: Length = Length::points(22 * 72);

/// How wide and high a picture is where it stands, by what the document says or else by its file, and whether that is made up.
pub fn sides(placed: &PlacedPicture, picture: &Picture) -> ([Length; 2], bool) {
    if let (Some(width), Some(height)) = (placed.width, placed.height) {
        return ([width, height], false);
    }
    // Both sides are as much shorter as the longest has to be.
    let natural = picture.natural_size().map(|sides| {
        let longest = sides[0].max(sides[1]);
        if longest <= PAGE {
            sides
        } else {
            sides.map(|side| side.scaled(PAGE.smallest(), longest.smallest()))
        }
    });
    let like = |known: Length, own: usize| {
        let natural = natural?;
        Some(known.scaled(natural[1 - own].smallest(), natural[own].smallest().max(1)))
    };
    let sides = match (placed.width, placed.height) {
        (Some(width), _) => [width, like(width, 0).unwrap_or(width)],
        (_, Some(height)) => [like(height, 1).unwrap_or(height), height],
        _ => natural.unwrap_or([USUAL; 2]),
    };
    (sides, natural.is_none())
}

#[cfg(test)]
mod tests {
    use docmeleon_text::{PictureId, PictureKind};

    use super::*;

    #[test]
    fn sides_that_are_not_said() {
        let gif = |data: &[u8]| Picture { kind: PictureKind::Gif, data: data.into() };
        let of = |data: &[u8], width: Option<i64>, height: Option<i64>| {
            let [width, height] = [width, height].map(|side| side.map(Length::points));
            sides(&PlacedPicture { width, height, ..PlacedPicture::new(PictureId(0)) }, &gif(data))
        };
        let points = |width: i64, height: i64| [Length::points(width), Length::points(height)];
        let two_by_one = b"GIF89a\xc0\0\x60\0";
        assert_eq!(of(two_by_one, None, None), (points(144, 72), false));
        assert_eq!(of(two_by_one, Some(20), None), (points(20, 10), false));
        assert_eq!(of(two_by_one, None, Some(20)), (points(40, 20), false));
        assert_eq!(of(two_by_one, Some(5), Some(20)), (points(5, 20), false));
        assert_eq!(of(b"GIF89a\0\x40\0\x20", None, None), (points(22 * 72, 11 * 72), false));
        assert_eq!(of(b"", None, Some(20)), (points(20, 20), true));
        assert_eq!(of(b"", None, None), (points(72, 72), true));
    }
}
