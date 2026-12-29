//! Pictures as Word had them before 97: a head that says how large they are, and behind it the picture itself. In files of Word 6
//! and 95 all are so, and in later ones those that were copied out of such files.
//!
//! The head is [MS-DOC] 2.9.190, and Microsoft's description of Word 97 of 2007 says what is behind it. How objects have theirs
//! was found by looking.

use std::borrow::Cow;

use docmeleon_core::{Budget, Error, Length};
use docmeleon_packing::bitmap::Bitmap;
use docmeleon_text::PictureKind;
use docmeleon_word::read::pictures::picture_of;

use crate::bytes::{long, part, short, word};

/// A picture that is a bitmap for one kind of screen. Others have a metafile.
const BITMAP: u16 = 99;
/// Where the metafile of an object starts. Before it stands how large it is, which its head says too.
const OF_OBJECT: usize = 8;
/// The second record of the metafile that stands before a picture of a Macintosh, for programs that cannot read that: a cross. Behind
/// this it says how long both are.
const CROSS: [u8; 20] = *b"\x0e\0\0\0\x26\x06\x0f\0\x12\0Word\xff\xff\x08\0\0\0";
const CROSS_AT: usize = 58;

/// A picture as the document has it: its kind and its bytes.
type Own<'d> = (PictureKind, Cow<'d, [u8]>);

/// What the head of a picture says of its size.
#[derive(Clone, Copy, Debug)]
pub(super) struct Head {
    /// How large all of it is, in twips.
    goal: [i64; 2],
    /// The size that it was given, in thousandths.
    scale: [i64; 2],
    /// What is cut off at the left, at the top, at the right and at the bottom, in twips.
    cut: [i64; 4],
}

impl Head {
    /// The head of a picture that stands in the text.
    pub(super) fn of(bytes: &[u8]) -> Head {
        let number = |at: usize| i64::from(word(bytes, at).unwrap_or(0));
        Head {
            goal: [28, 30].map(number),
            scale: [32, 34].map(number),
            cut: [36, 38, 40, 42].map(|at| i64::from(short(bytes, at).unwrap_or(0))),
        }
    }

    /// That of the picture of an object, where the numbers are twice as long.
    pub(super) fn of_object(bytes: &[u8]) -> Head {
        let number = |at: usize| {
            let number = long(bytes, at).unwrap_or(0) as i32;
            i64::from(number).clamp(i16::MIN.into(), u16::MAX.into())
        };
        Head { goal: [20, 24].map(number), scale: [44, 48].map(number), cut: [52, 56, 60, 64].map(number) }
    }

    /// How large it stands in the text.
    ///
    /// Before Word 2000 the head says too what is cut off, and then the scale is of what is left. In later versions that is
    /// nothing, and the scale is of all of it.
    pub(super) fn size(&self) -> [Option<Length>; 2] {
        [0, 1].map(|k| {
            let (goal, cut) = (self.goal[k], self.cut[k] + self.cut[k + 2]);
            let left = if cut < goal { goal - cut } else { goal };
            let scale = if self.scale[k] == 0 { 1000 } else { self.scale[k] };
            Some(Length::twips(left).scaled(scale, 1000)).filter(|length| *length > Length::ZERO)
        })
    }

    /// What is cut off at the top, at the right, at the bottom and at the left, of which `whole` is all of the picture.
    pub(super) fn crop(&self, whole: i64) -> [i64; 4] {
        [1, 2, 3, 0].map(|side| self.cut[side] * whole / self.goal[side % 2].max(1))
    }
}

/// The picture behind a head, which says that it is of this kind; none if it cannot be read.
pub(super) fn picture<'d>(
    kind: u16,
    head: &[u8],
    rest: &'d [u8],
    budget: &mut Budget,
) -> Result<Option<Own<'d>>, Error> {
    if kind == BITMAP {
        // It has to be all there, for what it says can be far more than a file has.
        let is_there = |bitmap: &Bitmap| {
            let rows = usize::from(bitmap.height) * usize::from(bitmap.planes);
            rows.saturating_mul(bitmap.row.into()) <= rest.len()
        };
        let Some(bitmap) = Bitmap::of(part(head, 14, 14), rest).filter(is_there) else { return Ok(None) };
        budget.memory(bitmap.dib_len())?;
        budget.work(bitmap.dib_len())?;
        return Ok(Some((PictureKind::Dib, Cow::Owned(bitmap.to_dib()))));
    }
    let own = mac_picture(rest).or_else(|| picture_of(rest).map(|(kind, from)| (kind, &rest[from..])));
    Ok(own.map(|(kind, own)| (kind, Cow::Borrowed(own))))
}

/// The picture of an object; none if it cannot be read.
pub(super) fn picture_of_object(bytes: &[u8]) -> Option<(PictureKind, &[u8])> {
    let rest = bytes.get(OF_OBJECT..)?;
    picture_of(rest).map(|(kind, from)| (kind, &rest[from..]))
}

/// The picture of a Macintosh behind the cross that stands for it, if this is that.
fn mac_picture(rest: &[u8]) -> Option<(PictureKind, &[u8])> {
    let sizes = CROSS_AT + CROSS.len();
    if part(rest, CROSS_AT, CROSS.len()) != CROSS {
        return None;
    }
    let own = part(rest, long(rest, sizes)? as usize, long(rest, sizes + 4)? as usize);
    let from = picture_of(own).filter(|(kind, _)| *kind == PictureKind::Pict).map_or(0, |(_, from)| from);
    Some((PictureKind::Pict, &own[from..])).filter(|(_, own)| !own.is_empty())
}
