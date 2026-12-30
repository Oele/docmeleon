//! What the codes in a text name: formats of paragraphs, sections, frames and more.

use docmeleon_core::Length;
use docmeleon_text::Sides;

use crate::file::{name, word};
use crate::parts::{Kind, reference};

/// What an object begins with says what it is.
pub(crate) const NAMES: u8 = 0x04;
const FORMAT: u8 = 0x06;
const FRAMES: u8 = 0x07;
const SECTION: u8 = 0x0a;
pub(crate) const OUTLINE: u8 = 0x0b;
const FRAME: u8 = 0x0c;

/// Where the names of the fields of a database are, and how many there may be.
const FIRST_NAME: usize = 0x196;
/// How many tab stops a paragraph can have, where they are, and how much of one says of which kind it is.
const STOPS: usize = 14;
const MOST_STOPS: usize = 32;
/// How long an entry of the list of the frames of a page is, and where it says which frame.
const ENTRY: usize = 20;
const WHICH: usize = 16;

pub(crate) fn twips(count: impl Into<i64>) -> Length {
    Length::twips(count.into())
}

fn signed(data: &[u8], at: usize) -> i16 {
    word(data, at).cast_signed()
}

fn byte(data: &[u8], at: usize) -> u8 {
    data.get(at).copied().unwrap_or_default()
}

/// The record of a document: the main text, a header, a footer or a frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Record {
    pub(crate) width: u16,
    pub(crate) height: u16,
    /// How far the header is from the top of the paper, and the footer from the bottom.
    pub(crate) header: u16,
    pub(crate) footer: u16,
    pub(crate) margins: Sides<u16>,
    pub(crate) kind: u16,
    /// Where its pages, objects, formats of paragraphs and text are.
    pub(crate) pages: (Kind, u16),
    pub(crate) objects: (Kind, u16),
    pub(crate) formats: (Kind, u16),
    pub(crate) text: (Kind, u16),
}

impl Record {
    pub(crate) fn of(data: &[u8]) -> Record {
        let at = |number: usize| word(data, 2 * number);
        Record {
            width: at(0),
            height: at(1),
            header: at(2),
            footer: at(3),
            margins: Sides { left: at(4), top: at(5), right: at(6), bottom: at(7) },
            kind: word(data, 0x2c),
            pages: reference(data, 0x2e),
            objects: reference(data, 0x32),
            formats: reference(data, 0x36),
            text: reference(data, 0x3a),
        }
    }
}

/// How a paragraph stands.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Format {
    /// The lowest two bits are the alignment.
    pub(crate) bits: u8,
    pub(crate) left: i16,
    pub(crate) first_line: i16,
    pub(crate) right: i16,
    /// Above, below and from line to line, in halves of lines.
    pub(crate) above: u8,
    pub(crate) below: u8,
    pub(crate) spacing: u8,
    pub(crate) stops: Vec<u16>,
}

impl Format {
    pub(crate) fn of(data: &[u8]) -> Option<Format> {
        let count = usize::from(byte(data, 13)).min(MOST_STOPS);
        (byte(data, 0) == FORMAT).then(|| Format {
            bits: byte(data, 2),
            left: signed(data, 4),
            first_line: signed(data, 6),
            right: signed(data, 8),
            above: byte(data, 10),
            below: byte(data, 11),
            spacing: byte(data, 12),
            stops: (0..count).map(|number| word(data, STOPS + 2 * number)).collect(),
        })
    }
}

/// A part of the text with columns, numbers of pages, an outline, a header and a footer of its own.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct SectionPart {
    /// The lowest three bits are the number of columns less one. The others say what is new.
    pub(crate) bits: u16,
    pub(crate) gap: u16,
    /// What kind of numbers its pages have, and the first of them.
    pub(crate) numbers: u16,
    pub(crate) first: u16,
    /// The number of the object that is its outline.
    pub(crate) outline: u16,
    pub(crate) header: Option<(Kind, u16)>,
    pub(crate) footer: Option<(Kind, u16)>,
}

impl SectionPart {
    pub(crate) fn of(data: &[u8]) -> Option<SectionPart> {
        let band = |at| Some(reference(data, at)).filter(|band| band.0 != (0, 0));
        (byte(data, 0) == SECTION).then(|| SectionPart {
            bits: word(data, 4),
            gap: word(data, 6),
            numbers: word(data, 8),
            first: word(data, 10),
            outline: word(data, 12),
            header: band(14),
            footer: band(18),
        })
    }
}

/// Something that stands in a line, or in a place of its own on a page.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Frame {
    /// What is in it.
    pub(crate) content: (Kind, u16),
    pub(crate) x: i16,
    pub(crate) y: i16,
}

impl Frame {
    pub(crate) fn of(data: &[u8]) -> Option<Frame> {
        (byte(data, 0) == FRAME).then(|| Frame {
            content: ((1, byte(data, 3)), word(data, 4)),
            x: signed(data, 14),
            y: signed(data, 16),
        })
    }
}

/// The numbers of the frames on a page, if it is a list of those.
pub(crate) fn frames(data: &[u8]) -> impl Iterator<Item = u16> {
    let count = if byte(data, 0) == FRAMES { usize::from(word(data, 2)) } else { 0 };
    let entries = data.get(4..).unwrap_or_default().as_chunks::<ENTRY>().0.iter();
    entries.take(count).map(|entry| word(&entry[..], WHICH))
}

/// The name of a field of a database, counted from 1.
pub(crate) fn field_name(data: &[u8], number: u16) -> Option<&[u8]> {
    if byte(data, 0) != NAMES || number == 0 {
        return None;
    }
    let mut rest = data.get(FIRST_NAME..)?;
    for _ in 1..number {
        rest = &rest[rest.iter().position(|&byte| byte == 0)? + 1..];
    }
    Some(name(rest, 0, rest.len())).filter(|name| !name.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_of_fields() {
        let data = [&[NAMES, 0xff][..], &[b'x'; FIRST_NAME - 2], b"First\0Last\0\0Zip Code\0"].concat();
        let name = |number| field_name(&data, number);
        assert_eq!(name(1), Some(&b"First"[..]));
        assert_eq!((name(2), name(3), name(4)), (Some(&b"Last"[..]), None, Some(&b"Zip Code"[..])));
        assert_eq!((name(0), name(5), name(6)), (None, None, None));
    }

    #[test]
    fn what_is_cut_off_is_nothing() {
        assert_eq!(Format::of(&[]), None);
        assert_eq!(Format::of(&[FORMAT, 0xff, 2]).unwrap().bits, 2);
        assert_eq!(SectionPart::of(&[SECTION]).unwrap(), SectionPart::default());
        assert_eq!(Frame::of(&[FRAME, 0xff, 0, 9, 7, 0]).unwrap().content, ((1, 9), 7));
        assert_eq!(frames(&[FRAMES, 0xff, 9, 0, 1]).count(), 0);
        assert_eq!(field_name(&[NAMES, 0xff], 1), None);
    }
}
