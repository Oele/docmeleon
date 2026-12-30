//! The chunks of a file, and what is in them.

use std::borrow::Cow;

use docmeleon_core::Error;

/// What a file begins with: the name of its first chunk, and a version.
const START: &[u8] = b"sdoc0001";
/// The names of the chunks.
const FONTS: &[u8; 4] = b"cset";
const SETTINGS: &[u8; 4] = b"sysp";
const PAGES: &[u8; 4] = b"pbuf";
const TEXT: &[u8; 4] = b"tebu";
const PICTURES: &[u8; 4] = b"hcim";
/// How many fonts a document can have, and how long a name is with its nought.
const FONT_COUNT: usize = 8;
const FONT_NAME: usize = 10;
/// Where the settings are that are known. Before them are the tab stops.
const STOPS: usize = 0x50;
/// How long the head of the list of pages is, and what it says of a page.
const PAGES_HEAD: usize = 32;
const PAGE: usize = 34;
/// How long the head of the pictures is, and of one of them the place where it stands.
const PICTURES_HEAD: usize = 16;
const PLACE: usize = 32;
/// Bits of a line that say that something is before its letters: one word that is not known, or the number of a page.
const HAS_MORE: u16 = 0x0001;
const HAS_PAGE: u16 = 0x0080;
/// So many lines behind each other are lines, and not other bytes that look like one.
const SURE: usize = 4;

/// A file of the word processor.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct File<'a> {
    data: Cow<'a, [u8]>,
}

/// One of the parts of a file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Chunk<'a> {
    /// Where its bytes begin in the file.
    pub place: usize,
    /// Its name: `tebu`.
    pub name: [u8; 4],
    /// Its bytes.
    pub data: &'a [u8],
    /// Whether all of it is there.
    pub is_whole: bool,
}

/// What was set in the program when the file was saved.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Settings {
    /// How wide a blank is at least, in 1/90 inch.
    pub blank: u16,
    /// The room between letters beyond their own, in 1/90 inch.
    pub spacing: u16,
    /// How far lines are apart, in 1/54 inch.
    pub pitch: u16,
}

/// Where a picture stands.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Placed {
    /// Where the file says so.
    pub place: usize,
    /// The [`Page::order`] of its page.
    pub page: u16,
    /// Its left edge, in 1/90 inch.
    pub x: u16,
    /// How low it stands, in 1/54 inch: that is the place of the line in it which `above` says.
    pub y: u16,
    /// How wide it is there, in 1/90 inch.
    pub width: u16,
    /// How high it is there, in 1/108 inch.
    pub height: u16,
    /// How far its top is above its place, in 1/108 inch.
    pub above: u16,
    /// The part of the picture that is shown, in dots: its left edge, its top, its width and its height.
    pub shown: [u16; 4],
    /// Which of the [`File::pictures`] it is.
    pub picture: u16,
}

/// A page. Heights are in 1/54 inch, and widths in 1/90.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Page {
    /// The number that the text has for it.
    pub index: u16,
    /// Its place among the pages, from 1. Pictures have that.
    pub order: u16,
    /// The number that is shown on it.
    pub number: u16,
    /// How high it is, with its header and its footer.
    pub height: u16,
    /// Where its left margin is.
    pub left: u16,
    /// Where its right one is, also from the left edge.
    pub right: u16,
    /// How high its header is.
    pub header: u16,
    /// How high its footer is.
    pub footer: u16,
}

/// What comes next in the text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Row<'a> {
    /// A line.
    Line(Line<'a>),
    /// Something else, that begins here. The next row is the next line that has others behind it.
    Broken(usize),
}

/// A line of the text, or the beginning or the end of a page.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Line<'a> {
    /// Where it begins in the file.
    pub place: usize,
    /// How much room is above it, in 1/54 inch. It is itself one lower.
    pub skip: u16,
    /// Bits that say what it is.
    pub flags: u16,
    /// A word before its letters: the index of a page, or something that is not known.
    pub more: Option<u16>,
    /// Its letters as they are in the file.
    pub data: &'a [u8],
}

/// A letter of a line.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Letter {
    /// Which letter of its font it is, below 128.
    pub code: u8,
    /// Which font, below 8.
    pub font: u8,
    /// How far it is from where the letter before it begins, or from the left edge, in 1/90 inch.
    pub distance: u16,
    /// Bits: 1 small, 2 tall, 4 italic, 8 bold, 16 wide.
    pub look: u8,
    /// Whether there is a line below it.
    pub is_underlined: bool,
    /// Four bits that are not known. In nearly all letters they are nought.
    pub more: u8,
}

/// Whether the bytes are those of a document of Signum!.
pub fn is_signum(data: &[u8]) -> bool {
    data.starts_with(START)
}

impl<'a> File<'a> {
    /// Takes the bytes of a file.
    pub fn parse(data: &'a [u8]) -> Result<File<'a>, Error> {
        if is_signum(data) { Ok(File { data: data.into() }) } else { Err(Error::NotThisFormat) }
    }

    /// The bytes of the file.
    pub fn to_bytes(&self) -> &[u8] {
        &self.data
    }

    /// The same without the bytes that it was read from.
    pub fn into_owned(self) -> File<'static> {
        File { data: self.data.into_owned().into() }
    }

    /// Its chunks, in the order of the file.
    pub fn chunks(&self) -> impl Iterator<Item = Chunk<'_>> {
        // The name of the first one has a version behind it.
        let mut at = 0;
        let mut head = START.len();
        std::iter::from_fn(move || {
            let name = *self.data.get(at..)?.first_chunk()?;
            let place = at + head + 4;
            let rest = self.data.get(place..)?;
            let len = usize::try_from(long(&self.data, at + head)).unwrap_or(usize::MAX);
            (at, head) = (place.saturating_add(len), 4);
            Some(Chunk { place, name, data: &rest[..len.min(rest.len())], is_whole: len <= rest.len() })
        })
    }

    fn chunk(&self, name: &[u8; 4]) -> Chunk<'_> {
        let nothing = Chunk { place: self.data.len(), name: *name, data: &[], is_whole: false };
        self.chunks().find(|chunk| chunk.name == *name).unwrap_or(nothing)
    }

    /// The names of the fonts, in the letters of the Atari; empty where there is none.
    pub fn fonts(&self) -> [&[u8]; FONT_COUNT] {
        let names = self.chunk(FONTS).data;
        std::array::from_fn(|at| {
            let name = names.get(at * FONT_NAME..).unwrap_or_default();
            name[..name.len().min(FONT_NAME)].split(|&byte| byte == 0).next().unwrap_or_default()
        })
    }

    /// What was set when the file was saved.
    pub fn settings(&self) -> Settings {
        let data = self.chunk(SETTINGS).data;
        Settings { blank: word(data, STOPS), spacing: word(data, STOPS + 2), pitch: word(data, STOPS + 4) }
    }

    /// The pages.
    pub fn pages(&self) -> impl Iterator<Item = Page> {
        let pages = self.chunk(PAGES).data.get(PAGES_HEAD..).unwrap_or_default();
        pages.as_chunks::<PAGE>().0.iter().map(|page| Page {
            index: word(page, 0),
            order: word(page, 2),
            number: word(page, 4),
            height: word(page, 6),
            left: word(page, 8),
            right: word(page, 10),
            header: word(page, 12),
            footer: word(page, 14),
        })
    }

    /// The text, line by line.
    pub fn rows(&self) -> impl Iterator<Item = Row<'_>> {
        let text = self.chunk(TEXT);
        // The first four bytes say how long the text is.
        let mut at = if text.data.len() < 4 { None } else { Some(4) };
        std::iter::from_fn(move || {
            let from = at.take()?;
            let place = text.place + from;
            let rest = &text.data[from..];
            // The text ends with the head of a line, of which only the first half says something.
            if matches!(rest.len(), 0 | 4) {
                return (!text.is_whole).then_some(Row::Broken(place));
            }
            if let Some(data) = line(rest) {
                at = Some(from + 4 + data.len());
                return Some(Row::Line(Line::new(place, word(rest, 0), data)));
            }
            at = (from + 1..text.data.len()).find(|&at| {
                let mut rest = &text.data[at..];
                (0..SURE).all(|_| {
                    let data = line(rest);
                    rest = data.map_or(rest, |data| &rest[4 + data.len()..]);
                    data.is_some()
                })
            });
            Some(Row::Broken(place))
        })
    }

    /// Where pictures stand on the pages.
    pub fn placed(&self) -> impl Iterator<Item = Placed> {
        let chunk = self.chunk(PICTURES);
        let places = self.places();
        places.as_chunks::<PLACE>().0.iter().enumerate().map(move |(at, data)| {
            let [page, x, y, width, height, above, left, top, wide, high] =
                std::array::from_fn(|at| word(data, 2 * at));
            Placed {
                place: chunk.place + PICTURES_HEAD + at * PLACE,
                page,
                x,
                y,
                width,
                height,
                above,
                shown: [left, top, wide, high],
                picture: word(data, 26),
            }
        })
    }

    fn places(&self) -> &[u8] {
        let data = self.chunk(PICTURES).data;
        let len = usize::try_from(long(data, 0)).unwrap_or(usize::MAX);
        let places = data.get(PICTURES_HEAD..).unwrap_or_default();
        &places[..len.min(places.len())]
    }

    /// The pictures, each with its head, as they are packed.
    pub fn pictures(&self) -> impl Iterator<Item = &[u8]> {
        let data = self.chunk(PICTURES).data;
        let mut rest = data.get(PICTURES_HEAD + self.places().len()..).unwrap_or_default();
        let count = word(data, 4);
        (0..count).map_while(move |_| {
            let len = usize::try_from(long(rest, 0)).unwrap_or(usize::MAX);
            let picture = &rest[..len.min(rest.len())];
            rest = &rest[picture.len()..];
            (picture.len() >= 4).then_some(picture)
        })
    }
}

/// The bytes of a line without its head, if it can be one: a word with bits that are known, and letters of two or four bytes.
fn line(rest: &[u8]) -> Option<&[u8]> {
    const KNOWN: u16 = 0xfc81;
    let data = rest.get(4..)?.get(..word(rest, 2).into())?;
    (data.len() % 2 == 0 && word(data, 0) & !KNOWN == 0).then_some(data)
}

impl<'a> Line<'a> {
    fn new(place: usize, skip: u16, data: &'a [u8]) -> Line<'a> {
        let flags = word(data, 0);
        let is_edge = flags & Line::IS_EDGE != 0;
        let has_more = flags & if is_edge { HAS_PAGE } else { HAS_MORE } != 0;
        Line {
            place,
            skip,
            flags,
            more: has_more.then(|| word(data, 2)),
            data: if is_edge { &[] } else { data.get(if has_more { 4 } else { 2 }..).unwrap_or_default() },
        }
    }

    const IS_EDGE: u16 = 0x8000;
    const BEGINS_PAGE: u16 = 0x4000;
    /// It stands on a line of the text, and not between two.
    pub(crate) const IS_MAIN: u16 = 0x0400;
    /// A paragraph begins with it.
    pub(crate) const IS_FIRST: u16 = 0x0800;

    /// Whether a page begins or ends here. Then there are no letters.
    pub fn is_edge(&self) -> bool {
        self.flags & Line::IS_EDGE != 0
    }

    /// Whether a page begins here.
    pub fn begins_page(&self) -> bool {
        self.is_edge() && self.flags & Line::BEGINS_PAGE != 0
    }

    /// Its letters, up to the first that cannot be one: that is None.
    pub fn letters(&self) -> impl Iterator<Item = Option<Letter>> {
        /// A letter in two bytes and not in four.
        const IS_SHORT: u16 = 0x8000;
        const IS_UNDERLINED: u16 = 0x4000;
        let mut rest = self.data;
        std::iter::from_fn(move || {
            if rest.is_empty() {
                return None;
            }
            let one = word(rest, 0);
            let code = (one & 0x7f) as u8;
            let letter = if rest.len() < 2 {
                None
            } else if one & IS_SHORT != 0 {
                let (font, distance) = ((one >> 7 & 3) as u8, one >> 9 & 0x3f);
                let letter = Letter { code, font, distance, ..Letter::default() };
                rest = &rest[2..];
                Some(letter)
            } else if rest.len() < 4 {
                None
            } else {
                let two = word(rest, 2);
                rest = &rest[4..];
                Some(Letter {
                    code,
                    font: (one >> 7 & 7) as u8,
                    distance: two & 0x7ff,
                    look: (two >> 11) as u8,
                    is_underlined: one & IS_UNDERLINED != 0,
                    more: (one >> 10 & 0xf) as u8,
                })
            };
            if letter.is_none() {
                rest = &[];
            }
            Some(letter)
        })
    }
}

/// Two bytes, the high one first, or 0 if they are not there.
pub(crate) fn word(data: &[u8], at: usize) -> u16 {
    data.get(at..).and_then(|rest| rest.first_chunk()).map_or(0, |bytes| u16::from_be_bytes(*bytes))
}

/// The same with four bytes.
pub(crate) fn long(data: &[u8], at: usize) -> u32 {
    data.get(at..).and_then(|rest| rest.first_chunk()).map_or(0, |bytes| u32::from_be_bytes(*bytes))
}
