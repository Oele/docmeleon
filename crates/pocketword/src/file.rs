//! The blocks of a file and what is in them.

use std::borrow::Cow;

use docmeleon_core::Error;

const MARK: &[u8] = b"{\\pwi";
/// Where the first block begins.
const HEAD: usize = 14;
/// How long the start of a block is: its kind, its number, and its length in numbers of four bytes.
const BLOCK: usize = 6;
/// Kinds of blocks.
const FONTS: u16 = 0;
const PAPER: u16 = 7;
const VIEW: u16 = 8;
const ORDER: u16 = 0x40;
const PARAGRAPH: u16 = 0x41;
const LINES: u16 = 0x42;
const OBJECT: u16 = 0x54;
const END: u16 = 0x82;
/// Two of which only the number was seen.
const EMPTY: [u16; 2] = [0x14, 0x15];
/// A font: what is before its name, and how long the name can be.
const BEFORE_FONTS: usize = 16;
const BEFORE_NAME: usize = 16;
const NAME: usize = 64;
/// What is before the text of a paragraph.
const BEFORE_TEXT: usize = 24;
/// Where the text of a paragraph begins in its block.
pub(crate) const TEXT: usize = BLOCK + BEFORE_TEXT;

/// A document of Pocket Word.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct File<'a> {
    data: Cow<'a, [u8]>,
}

/// One block of a file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Part<'a> {
    /// The fonts.
    Fonts(Vec<Font>),
    /// The paper.
    Paper(Paper),
    /// How the document was shown, with the number that Windows has for its language.
    Language(u16),
    /// A paragraph.
    Paragraph(Paragraph<'a>),
    /// What was drawn or spoken. How that is kept is not known.
    Object,
    /// How long paragraphs and their lines are, and other things of which a document is no worse without.
    Nothing,
    /// Something that is not known.
    Unknown,
}

/// A font.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Font {
    /// The number by which the text calls it.
    pub number: u16,
    /// Its name.
    pub name: String,
}

/// The paper, in twentieths of a point.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Paper {
    /// How wide it is. It can be the width of the screen instead.
    pub width: u32,
    /// How high it is.
    pub height: u32,
    /// The margins: left, right, top and bottom.
    pub margins: [u32; 4],
}

/// A paragraph. Its indents are in 432nds of an inch.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Paragraph<'a> {
    /// The indent of the first line, beyond that of the others.
    pub first_line: i16,
    /// The indent at the left.
    pub left: i16,
    /// Whether a bullet stands before it.
    pub has_bullet: bool,
    /// Two numbers that were 0 in all files. One of them must be the indent at the right.
    pub others: [i16; 2],
    /// Along which edge the lines are: 0 the left one, 1 the right one, 2 neither, 3 both.
    pub alignment: u8,
    /// Its text, with codes in it.
    pub text: &'a [u8],
}

/// A piece of the text of a paragraph.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Code<'a> {
    /// Letters of ASCII.
    Letters(&'a [u8]),
    /// Another letter, by its number in Unicode.
    Letter(u16),
    /// One by its number in the character set of Windows in the West.
    Byte(u8),
    /// A tab.
    Tab,
    /// The end of the paragraph.
    End,
    /// The number of the font from here on.
    Font(u16),
    /// The size of the letters from here on, in points.
    Size(u16),
    /// Their colour.
    Color(u16),
    /// How heavy they are: 4 is usual, 7 is bold.
    Weight(u16),
    /// Whether they are italic.
    Italic(bool),
    /// Whether there is a line below them.
    Underlined(bool),
    /// The number of the block with what stands here.
    Object(u16),
    /// Something that the program itself cannot show, but keeps for a document that came from Word: what it is, and how much.
    Kept(u16, Option<u32>),
    /// Something that is not known.
    Unknown,
}

/// Whether the bytes are those of a document of Pocket Word.
pub fn is_pocket_word(data: &[u8]) -> bool {
    data.starts_with(MARK) && data.len() >= HEAD
}

impl<'a> File<'a> {
    /// Takes the bytes of a file.
    pub fn parse(data: &'a [u8]) -> Result<File<'a>, Error> {
        if is_pocket_word(data) { Ok(File { data: data.into() }) } else { Err(Error::NotThisFormat) }
    }

    /// The bytes of the file.
    pub fn to_bytes(&self) -> &[u8] {
        &self.data
    }

    /// The same without the bytes that it was read from.
    pub fn into_owned(self) -> File<'static> {
        File { data: self.data.into_owned().into() }
    }

    /// The blocks, each with where it begins. There is none at the place where the file is broken off.
    pub fn parts(&self) -> impl Iterator<Item = (usize, Option<Part<'_>>)> {
        let mut at = Some(HEAD);
        std::iter::from_fn(move || {
            let place = at.take()?;
            let start = self.data.get(place..).and_then(|rest| rest.split_at_checked(BLOCK));
            let Some((start, rest)) = start else { return Some((place, None)) };
            let len = 4 * usize::from(word(start, 4));
            let kind = word(start, 0);
            // Behind the last block a few bytes may stand.
            at = (kind != END).then_some(place + BLOCK + len);
            Some((place, Some(Part::parse(kind, &rest[..len.min(rest.len())]))))
        })
    }
}

impl Part<'_> {
    fn parse(kind: u16, data: &[u8]) -> Part<'_> {
        match kind {
            FONTS => {
                let (fonts, _) = data.get(BEFORE_FONTS..).unwrap_or_default().as_chunks();
                Part::Fonts(fonts.iter().map(Font::parse).collect())
            }
            PAPER => {
                let long = |at| u32::from(word(data, at)) | u32::from(word(data, at + 2)) << 16;
                Part::Paper(Paper { width: long(4), height: long(8), margins: [16, 20, 24, 28].map(long) })
            }
            VIEW => Part::Language(word(data, data.len().saturating_sub(8))),
            PARAGRAPH => {
                let text = data.get(BEFORE_TEXT..).unwrap_or_default();
                let signed = |at| word(data, at) as i16;
                Part::Paragraph(Paragraph {
                    first_line: signed(12),
                    left: signed(14),
                    has_bullet: word(data, 18) & 0xff != 0,
                    alignment: (word(data, 18) >> 8) as u8,
                    others: [10, 16].map(signed),
                    text: &text[..usize::from(word(data, 2)).min(text.len())],
                })
            }
            OBJECT => Part::Object,
            ORDER | LINES | END => Part::Nothing,
            _ if EMPTY.contains(&kind) => Part::Nothing,
            _ => Part::Unknown,
        }
    }
}

impl Font {
    fn parse(data: &[u8; BEFORE_NAME + NAME]) -> Font {
        let (name, _) = data[BEFORE_NAME..].as_chunks();
        let name = name.iter().map(|pair| u16::from_le_bytes(*pair));
        let name: Vec<u16> = name.take_while(|&letter| letter != 0).collect();
        Font { number: word(data, 0), name: String::from_utf16_lossy(&name) }
    }
}

/// The pieces of a text, each with where it begins.
pub fn codes(text: &[u8]) -> impl Iterator<Item = (usize, Code<'_>)> {
    let mut at = 0;
    std::iter::from_fn(move || {
        let place = at;
        let rest = text.get(at..)?;
        let &first = rest.first()?;
        let number = |at| rest.get(at..at + 2).map(|pair| word(pair, 0));
        let long = |at| Some(u32::from(number(at)?) | u32::from(number(at + 2)?) << 16);
        let next = rest.get(1).copied();
        // One that is cut off is not known.
        let found = match (first, next) {
            (b' '..=b'~', _) => {
                let len = rest.iter().take_while(|byte| matches!(byte, b' '..=b'~')).count();
                Some((Code::Letters(&rest[..len]), len))
            }
            (0x80..=0xbf, Some(next)) => {
                Some((Code::Letter(u16::from(next) << 6 | u16::from(first & 0x3f)), 2))
            }
            (0xc1, Some(byte)) => Some((Code::Byte(byte), 2)),
            (0xc4, Some(0)) => Some((Code::End, 2)),
            (0xc4, Some(4)) => Some((Code::Tab, 2)),
            (0xc4, Some(0x19)) | (0xef, Some(0x11)) => number(2).map(|what| (Code::Kept(what, None), 4)),
            (0xc4, Some(0x1b)) | (0xf1, Some(0x13)) => {
                number(2).zip(long(4)).map(|(what, value)| (Code::Kept(what, Some(value)), 8))
            }
            (0xc4, Some(_)) => Some((Code::Unknown, 2)),
            (0xc5, _) => number(1).map(|number| (Code::Object(number), 3)),
            (0xe5, _) => number(1).map(|number| (Code::Font(number), 3)),
            (0xe6, _) => number(1).map(|number| (Code::Size(number), 3)),
            (0xe7, _) => number(1).map(|number| (Code::Color(number), 3)),
            (0xe8, _) => number(1).map(|number| (Code::Weight(number), 3)),
            (0xe9, Some(is)) => Some((Code::Italic(is != 0), 2)),
            (0xea, Some(is)) => Some((Code::Underlined(is != 0), 2)),
            _ => None,
        };
        let (code, len) = found.unwrap_or((Code::Unknown, 1));
        at += len;
        Some((place, code))
    })
}

/// A number of two bytes, or 0 behind the end.
fn word(data: &[u8], at: usize) -> u16 {
    data.get(at..).and_then(|rest| rest.first_chunk()).map_or(0, |bytes| u16::from_le_bytes(*bytes))
}
