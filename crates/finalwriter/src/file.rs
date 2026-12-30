//! The chunks of a file.

use std::borrow::Cow;

use docmeleon_core::{Error, Length, Unit};
use docmeleon_packing::iff::{Chunks, Form, Name};

/// What the form is called.
const SWRT: Name = *b"SWRT";
/// All places on paper are in these.
const TENTH: Unit = Unit::per_inch(720);

/// A file, of which only the name of its form has been looked at.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct File<'a> {
    data: Cow<'a, [u8]>,
}

/// Whether a file is a document of Final Writer or Final Copy.
pub fn is_final_writer(data: &[u8]) -> bool {
    Form::of(data).is_some_and(|form| form.name == SWRT)
}

impl<'a> File<'a> {
    /// Takes a file, and looks whether it is one of Final Writer or Final Copy.
    pub fn parse(data: &'a [u8]) -> Result<File<'a>, Error> {
        if is_final_writer(data) { Ok(File { data: Cow::Borrowed(data) }) } else { Err(Error::NotThisFormat) }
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

/// Two bytes of a chunk as a number; 0 if they are not there.
pub(crate) fn word(data: &[u8], at: usize) -> u16 {
    data.get(at..).and_then(<[u8]>::first_chunk).map_or(0, |bytes| u16::from_be_bytes(*bytes))
}

/// Four bytes of a chunk as a number; 0 if they are not there.
pub(crate) fn long(data: &[u8], at: usize) -> u32 {
    data.get(at..).and_then(<[u8]>::first_chunk).map_or(0, |bytes| u32::from_be_bytes(*bytes))
}

pub(crate) fn byte(data: &[u8], at: usize) -> u8 {
    data.get(at).copied().unwrap_or(0)
}

/// Letters from a place on, up to a byte 0.
pub(crate) fn name(data: &[u8], at: usize) -> String {
    data.get(at..)
        .unwrap_or_default()
        .iter()
        .take_while(|&&byte| byte != 0)
        .copied()
        .map(char::from)
        .collect()
}

/// So many tenths of a point.
pub(crate) fn tenths(count: impl Into<i64>) -> Length {
    Length::new(count.into(), TENTH)
}

/// The bits of a paragraph that say how it is aligned.
pub(crate) const RIGHT: u16 = 2;
pub(crate) const CENTERED: u16 = 4;
pub(crate) const JUSTIFIED: u16 = 8;
/// It starts a new page.
const NEW_PAGE: u16 = 0x20;
/// How high lines are: one of four bits, of which we know two.
const FIXED: u16 = 0x40;
const MORE: u16 = 0x200;
const LINES: u16 = 0x3c0;
/// It stays with the next one.
const WITH_NEXT: u16 = 0x2000;

/// How high the lines of a paragraph are.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Lines {
    /// In thousandths of the size of their letters.
    Of(u16),
    /// As high as the letters say, in points.
    Fixed,
    /// By a rule that we do not know.
    Unknown,
}

impl Default for Lines {
    fn default() -> Lines {
        Lines::Of(USUAL_LINES)
    }
}

/// What lines are if nobody set anything.
pub(crate) const USUAL_LINES: u16 = 1180;

/// What a paragraph is like. Its places are measured from the edges of the text.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Rule {
    pub(crate) left: u16,
    pub(crate) right: u16,
    pub(crate) first: u16,
    pub(crate) alignment: u16,
    pub(crate) style: u8,
    pub(crate) is_new_page: bool,
    pub(crate) is_with_next: bool,
    pub(crate) lines: Lines,
}

impl Rule {
    /// From a chunk `RULE`.
    pub(crate) fn of(data: &[u8]) -> Rule {
        let bits = word(data, 8);
        Rule {
            left: word(data, 0),
            right: word(data, 2),
            first: word(data, 4),
            alignment: bits & 15,
            style: byte(data, 11),
            is_new_page: bits & NEW_PAGE != 0,
            is_with_next: bits & WITH_NEXT != 0,
            lines: match bits & LINES {
                MORE => Lines::Of(word(data, 6).saturating_add(1000)),
                FIXED => Lines::Fixed,
                _ => Lines::Unknown,
            },
        }
    }
}

/// How letters look: the font and the colour by their numbers.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(crate) struct Look {
    pub(crate) font: u16,
    pub(crate) size: u16,
    pub(crate) color: u8,
    pub(crate) style: u8,
    /// Bits of which one is known.
    pub(crate) more: u8,
    /// So many points higher.
    pub(crate) raised: i8,
    /// How wide they are, in per cent.
    pub(crate) width: u16,
}

/// What letters are, if not letters.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Kind {
    #[default]
    Letters,
    Date,
    PageNumber,
}

/// Letters that look alike, from a chunk `ATTR`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Run {
    pub(crate) len: usize,
    pub(crate) look: Look,
    pub(crate) kind: Kind,
    /// How high a line with them is, in points, if the paragraph says that this is fixed.
    pub(crate) line: u16,
}

impl Run {
    pub(crate) fn of(data: &[u8]) -> Run {
        let look = Look {
            font: word(data, 4),
            size: word(data, 6),
            color: byte(data, 8),
            style: byte(data, 9),
            more: byte(data, 10),
            raised: byte(data, 16) as i8,
            width: word(data, 18),
        };
        let kind = match byte(data, 11) {
            2 => Kind::Date,
            4 => Kind::PageNumber,
            _ => Kind::Letters,
        };
        Run { len: long(data, 0) as usize, look, kind, line: word(data, 20) }
    }
}
