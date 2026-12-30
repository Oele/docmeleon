//! The parts of a file, and the codes in its text.

use std::borrow::Cow;

use docmeleon_core::Error;

/// What files begin with.
const MARK: &[u8] = b"\rDOC\0";
/// Where the head says how many lines a page has, what follows it, and the byte before the text.
const LINES: usize = 16;
const REST: std::ops::Range<usize> = 17..21;
const START: usize = 21;
/// Where the text begins.
pub(crate) const HEAD: usize = START + 1;

/// The end of a text.
const END: u8 = 0x1a;

/// A document of DeskMate's Text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct File<'a> {
    data: Cow<'a, [u8]>,
}

/// A piece of the text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Code<'a> {
    /// Letters of the first PCs.
    Letters(&'a [u8]),
    /// The end of a paragraph.
    Return,
    /// To the next tab stop.
    Tab,
    /// Bold from here on, or no longer.
    Bold(bool),
    /// Underlined from here on, or no longer.
    Underline(bool),
    /// How many letters paragraphs are indented from here on.
    Indents {
        /// The first line.
        first: u8,
        /// The others.
        left: u8,
        /// The other side.
        right: u8,
    },
    /// Something that the program fills in: what it is, and what stands for it. 9 is the number of the page.
    Field(u8, &'a [u8]),
    /// A drawing.
    Drawing(&'a [u8]),
    /// Any other byte that is no letter.
    Unknown(u8),
}

/// Whether the bytes are those of a document of DeskMate's Text.
pub fn is_deskmate(data: &[u8]) -> bool {
    data.starts_with(MARK) && data.get(START) == Some(&1) && data[LINES] != 0
}

impl<'a> File<'a> {
    /// Takes the bytes of a file.
    pub fn parse(data: &'a [u8]) -> Result<File<'a>, Error> {
        if is_deskmate(data) { Ok(File { data: data.into() }) } else { Err(Error::NotThisFormat) }
    }

    /// The bytes of the file.
    pub fn to_bytes(&self) -> &[u8] {
        &self.data
    }

    /// The same without the bytes that it was read from.
    pub fn into_owned(self) -> File<'static> {
        File { data: self.data.into_owned().into() }
    }

    /// How many lines a page has.
    pub fn lines(&self) -> u8 {
        self.data[LINES]
    }

    /// Four bytes of the head of which it is not known what they say. Nearly always they are 0.
    pub fn rest(&self) -> &[u8] {
        &self.data[REST]
    }

    /// The text, with all that is behind it.
    pub fn text(&self) -> &[u8] {
        &self.data[HEAD..]
    }
}

/// The pieces of a text, each with where it begins, up to its end.
pub fn codes(text: &[u8]) -> impl Iterator<Item = (usize, Code<'_>)> {
    let mut at = 0;
    std::iter::from_fn(move || {
        let place = at;
        let (code, len) = first(&text[at..])?;
        at += len;
        Some((place, code))
    })
}

/// The first piece of a text, and how long it is.
fn first(text: &[u8]) -> Option<(Code<'_>, usize)> {
    let &byte = text.first()?;
    let one = |code| Some((code, 1));
    match byte {
        END => None,
        b'\r' => Some((Code::Return, if text.get(1) == Some(&b'\n') { 2 } else { 1 })),
        // Files that went over other systems may have lost the other half.
        b'\n' => one(Code::Return),
        b'\t' => one(Code::Tab),
        0x10 | 0x11 => one(Code::Underline(byte == 0x11)),
        0x12 | 0x13 => one(Code::Bold(byte == 0x13)),
        0x01 => Some(drawing(text).unwrap_or((Code::Unknown(byte), 1))),
        0x03 => match *text {
            [_, first, left, right, 0x04, ..] => Some((Code::Indents { first, left, right }, 5)),
            _ => one(Code::Unknown(byte)),
        },
        0x05 => Some(field(text).unwrap_or((Code::Unknown(byte), 1))),
        ..b' ' => one(Code::Unknown(byte)),
        _ => {
            let len = text.iter().take_while(|&&byte| byte >= b' ').count();
            Some((Code::Letters(&text[..len]), len))
        }
    }
}

/// 01, how long it is in four bytes, the drawing, the lower half of the length again, 02.
fn drawing(text: &[u8]) -> Option<(Code<'_>, usize)> {
    const BEFORE: usize = 5;
    let len: [u8; 4] = text.get(1..BEFORE)?.try_into().ok()?;
    let end = BEFORE.checked_add(usize::try_from(u32::from_le_bytes(len)).ok()?)?;
    let behind = text.get(end..end.checked_add(3)?)?;
    (behind == [len[0], len[1], 0x02]).then(|| (Code::Drawing(&text[BEFORE..end]), end + 3))
}

/// 05, what it is, letters, 06.
fn field(text: &[u8]) -> Option<(Code<'_>, usize)> {
    /// More letters than any number or date has.
    const MOST: usize = 80;
    let (&kind, rest) = text.get(1..)?.split_first()?;
    let len = rest.iter().take(MOST).take_while(|&&byte| byte >= b' ').count();
    (rest.get(len) == Some(&0x06)).then(|| (Code::Field(kind, &rest[..len]), len + 3))
}
