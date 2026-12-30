//! The chunks of a file.

use std::borrow::Cow;

use docmeleon_core::{Error, Length, Unit};
use docmeleon_packing::iff::{Chunks, Form, Name};

/// What the form is called.
const WORD: Name = *b"WORD";
/// All places on paper are in these.
const TENTH: Unit = Unit::per_inch(720);

/// A file, of which only the name of its form has been looked at.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct File<'a> {
    data: Cow<'a, [u8]>,
}

/// Whether a file is a document of ProWrite.
pub fn is_prowrite(data: &[u8]) -> bool {
    Form::of(data).is_some_and(|form| form.name == WORD)
}

impl<'a> File<'a> {
    /// Takes a file, and looks whether it is one of ProWrite.
    pub fn parse(data: &'a [u8]) -> Result<File<'a>, Error> {
        if is_prowrite(data) { Ok(File { data: Cow::Borrowed(data) }) } else { Err(Error::NotThisFormat) }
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

pub(crate) fn byte(data: &[u8], at: usize) -> u8 {
    data.get(at).copied().unwrap_or(0)
}

/// So many tenths of a point.
pub(crate) fn tenths(count: impl Into<i64>) -> Length {
    Length::new(count.into(), TENTH)
}

/// What a paragraph is like, and the look of its first letter.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Para {
    /// Where the first line starts and where the others do, from the left edge of the page.
    pub(crate) first: u16,
    pub(crate) left: u16,
    pub(crate) right: u16,
    pub(crate) spacing: u8,
    pub(crate) alignment: u8,
    pub(crate) look: Look,
    /// Something of later versions that we do not know.
    pub(crate) other: u8,
}

/// How letters look: the font by its number, the bits of the style, whether they are raised, the colour by its number, and the size if the
/// font does not say it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(crate) struct Look {
    pub(crate) font: u8,
    pub(crate) style: u8,
    pub(crate) raised: u8,
    pub(crate) color: u8,
    pub(crate) size: u8,
}

impl Look {
    fn of(data: &[u8], size: usize) -> Look {
        let of = |at| byte(data, at);
        Look { font: of(0), style: of(1), raised: of(2), color: of(3), size: of(size) }
    }
}

impl Para {
    /// From a chunk `PARA`.
    pub(crate) fn of(data: &[u8]) -> Para {
        Para {
            first: word(data, 0),
            left: word(data, 2),
            right: word(data, 4),
            spacing: byte(data, 6),
            alignment: byte(data, 7),
            look: Look::of(data.get(8..).unwrap_or_default(), 7),
            other: byte(data, 12),
        }
    }
}

/// How many bytes say one change of the look.
pub(crate) const CHANGE: usize = 8;

/// The changes of a look in a text, from a chunk `FSCC`: from which letter on, and what.
pub(crate) fn changes(data: &[u8]) -> impl Iterator<Item = (usize, Look)> {
    data.as_chunks::<CHANGE>().0.iter().map(|change| (word(change, 0).into(), Look::of(&change[2..], 5)))
}
