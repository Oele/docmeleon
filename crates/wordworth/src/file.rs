//! The chunks of a file.

use std::borrow::Cow;

use docmeleon_core::{Error, Length, Unit};
use docmeleon_packing::iff::{Chunks, Form, Name};

/// What the form is called, and also each text in it that stands by itself.
pub(crate) const WOWO: Name = *b"WOWO";
/// All places on paper are in these.
const THOUSANDTH: Unit = Unit::per_inch(72_000);
/// No place is further away than eight feet.
const MOST: i64 = 7_000_000;

/// A file, of which only the name of its form has been looked at.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct File<'a> {
    data: Cow<'a, [u8]>,
}

/// Whether a file is a document of Wordworth.
pub fn is_wordworth(data: &[u8]) -> bool {
    Form::of(data).is_some_and(|form| form.name == WOWO)
}

impl<'a> File<'a> {
    /// Takes a file, and looks whether it is one of Wordworth.
    pub fn parse(data: &'a [u8]) -> Result<File<'a>, Error> {
        if is_wordworth(data) { Ok(File { data: Cow::Borrowed(data) }) } else { Err(Error::NotThisFormat) }
    }

    /// The bytes of the file.
    pub fn to_bytes(&self) -> Vec<u8> {
        self.data.to_vec()
    }

    /// The file with bytes of its own.
    pub fn into_owned(self) -> File<'static> {
        File { data: Cow::Owned(self.data.into_owned()) }
    }

    pub(crate) fn len(&self) -> usize {
        self.data.len()
    }

    pub(crate) fn chunks(&self) -> Option<Chunks<'_>> {
        Form::of(&self.data).map(|form| form.chunks)
    }
}

pub(crate) fn byte(data: &[u8], at: usize) -> u8 {
    data.get(at).copied().unwrap_or(0)
}

/// Two bytes of a chunk as a number; 0 if they are not there.
pub(crate) fn word(data: &[u8], at: usize) -> u16 {
    data.get(at..).and_then(<[u8]>::first_chunk).map_or(0, |bytes| u16::from_be_bytes(*bytes))
}

/// Four bytes, the same.
pub(crate) fn long(data: &[u8], at: usize) -> u32 {
    data.get(at..).and_then(<[u8]>::first_chunk).map_or(0, |bytes| u32::from_be_bytes(*bytes))
}

/// A place on paper, in thousandths of a point.
pub(crate) fn place(data: &[u8], at: usize) -> i64 {
    i64::from(long(data, at)).min(MOST)
}

/// So many thousandths of a point.
pub(crate) fn thousandths(count: i64) -> Length {
    Length::new(count, THOUSANDTH)
}

/// Letters up to a byte 0, of ISO 8859-1.
pub(crate) fn name(data: &[u8]) -> String {
    let end = data.iter().position(|&byte| byte == 0).unwrap_or(data.len());
    data[..end].iter().copied().map(char::from).filter(|letter| !letter.is_control()).collect()
}

/// How letters look: the font and the colour by their numbers, and the bits of the style.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(crate) struct Look {
    pub(crate) font: u8,
    pub(crate) style: u8,
    pub(crate) color: u8,
    /// Something more that we do not know.
    pub(crate) has_more: bool,
}

/// The first version with colours that have names. Those before it have the number of a pen.
const NAMED_COLORS: u32 = 3;

impl Look {
    /// From five bytes: the font, the style, something more, the colour, and something more again.
    pub(crate) fn of(data: &[u8], version: u32) -> Look {
        let [font, style, more, color, last] = [0, 1, 2, 3, 4].map(|at| byte(data, at));
        let has_more = more != 0 || style & !7 != 0;
        if version < NAMED_COLORS {
            // The first pen is that of text, and the last byte the pen of the paper.
            Look { font, style, color: 0, has_more: has_more || color > 1 }
        } else {
            Look { font, style, color, has_more: has_more || last != 0 }
        }
    }
}

/// What a paragraph is like, and the look of its first letter. Places are measured from the edges of the page or of a box.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Para {
    pub(crate) first: i64,
    pub(crate) left: i64,
    pub(crate) right: i64,
    /// How far tab stops are apart where there are no others.
    pub(crate) tab: i64,
    pub(crate) height: Height,
    pub(crate) alignment: u8,
    /// The room above and below, in points.
    pub(crate) above: u8,
    pub(crate) below: u8,
    pub(crate) look: Look,
    pub(crate) is_together: bool,
    pub(crate) is_hyphenated: bool,
    /// What fills the room before tab stops.
    pub(crate) fill: u8,
    /// The number of its style, or 0.
    pub(crate) style: u16,
    /// Something that we do not know.
    pub(crate) has_more: bool,
}

/// How high lines are.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Height {
    /// What suits the letters: a fifth more than their size.
    #[default]
    Auto,
    /// With more room above them, for accents on capitals.
    Loose,
    Points(u8),
}

impl Height {
    /// From two bytes: the number of points, and what it is that holds.
    pub(crate) fn of(data: &[u8], version: u32) -> Height {
        match (byte(data, 0), byte(data, 1)) {
            // The first versions have no more than this.
            (_, 0) if version < NAMED_COLORS => Height::Auto,
            (_, 0) => Height::Loose,
            // Six and eight to an inch.
            (_, 1) => Height::Points(12),
            (_, 2) => Height::Points(9),
            (points, 3) if points > 0 => Height::Points(points),
            _ => Height::Auto,
        }
    }
}

impl Default for Para {
    fn default() -> Para {
        Para {
            first: 0,
            left: 0,
            right: 0,
            tab: 0,
            height: Height::Auto,
            alignment: 0,
            above: 0,
            below: 0,
            look: Look { font: 0xff, ..Look::default() },
            is_together: false,
            is_hyphenated: false,
            fill: b' ',
            style: 0,
            has_more: false,
        }
    }
}

impl Para {
    /// From a chunk `WPAR`.
    pub(crate) fn of(data: &[u8], version: u32) -> Para {
        // The first version ends here, with bytes that mean nothing.
        let is_short = data.len() < 36;
        let late = |at| if is_short { 0 } else { byte(data, at) };
        Para {
            first: place(data, 0),
            left: place(data, 4),
            right: place(data, 8),
            tab: place(data, 12),
            height: Height::of(data.get(16..).unwrap_or_default(), version),
            alignment: byte(data, 18),
            above: byte(data, 19),
            below: byte(data, 20),
            look: Look::of(data.get(21..).unwrap_or_default(), version),
            is_together: late(27) != 0,
            is_hyphenated: late(28) != 0,
            fill: late(32),
            style: if is_short { 0 } else { word(data, 34) },
            has_more: late(26) != 0,
        }
    }
}

/// How many bytes say one change of the look.
pub(crate) const CHANGE: usize = 12;

/// The changes of a look in a text, from a chunk `WFSC`: from which letter on, and what.
pub(crate) fn changes(data: &[u8], version: u32) -> impl Iterator<Item = (usize, Look)> {
    let of = move |change: &[u8; CHANGE]| (long(change, 0) as usize, Look::of(&change[4..], version));
    data.as_chunks::<CHANGE>().0.iter().map(of)
}

/// Where a box or a table is on its page.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Spot {
    pub(crate) left: i64,
    pub(crate) top: i64,
    pub(crate) width: i64,
    pub(crate) height: i64,
}

impl Spot {
    /// From the head of an object.
    pub(crate) fn of(data: &[u8]) -> Spot {
        let [left, top, width, height] = [2, 7, 12, 17].map(|at| place(data, at));
        Spot { left, top, width, height }
    }
}
