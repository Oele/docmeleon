//! The parts of a file, and the codes in its text.

use std::borrow::Cow;

use docmeleon_core::Error;

/// What files begin with: those of Tempus Word, and those of its smaller version Junior, which are the same otherwise.
const MARKS: [&[u8]; 2] = [b"\tT_WORD\t", b"\tJ_WORD\t"];
/// Where the things of the head are, and how long they are.
const AUTHOR: (usize, usize) = (0x1e, 20);
const TITLE: (usize, usize) = (0x34, 40);
const FONTS: usize = 0x6f;
const FONT_LEN: usize = 14;
const EDITOR: (usize, usize) = (0x330, 20);
const KEY_WORDS: [(usize, usize); 2] = [(0x344, 40), (0x36c, 40)];
const SAVED: usize = 0x3a2;
const VERSION: (usize, usize) = (0x475, 4);
const HAS_STYLES: usize = 0x48b;
/// How long the tab stops, the layouts, the headers and the footers are.
const LENGTHS: [usize; 4] = [0x48c, 0x490, 0x496, 0x49a];
const HEAD: usize = 0x4d4;
/// How many fonts a file can name, and how many styles it can have.
pub(crate) const FONT_COUNT: usize = 32;
const STYLE_COUNT: usize = 32;
const STYLE_LEN: usize = 108;
/// Long codes: for tab stops, if this follows, and for layouts.
const TABS: u8 = 0x25;
const ARE_STOPS: u8 = 2;
const LAYOUT: u8 = 0x2f;
/// How many words the half of a layout has, and how many rectangles.
const HALF: usize = 115;
const RECTS: usize = 11;
const RECT: usize = 10;
/// What a code begins with, and what the end of a long one has behind that.
const ESCAPE: u8 = 0x1b;
const CLOSE: u8 = 1;
const PAGE_END: u8 = 0x0c;
/// What is before the text of a page.
const PAGE_HEAD: usize = 8;

/// A document of Tempus Word.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct File<'a> {
    data: Cow<'a, [u8]>,
}

/// What is in a file. Text is in the character set of the Atari ST.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Parts<'a> {
    /// Who wrote it.
    pub author: &'a [u8],
    /// Who worked on it last.
    pub editor: &'a [u8],
    /// What it is called.
    pub title: &'a [u8],
    /// Words to find it by.
    pub key_words: [&'a [u8]; 2],
    /// The day, the month and the year in which it was saved.
    pub saved: [u8; 3],
    /// The version of the program: four letters, such as "2.10".
    pub version: &'a [u8],
    /// The names of its fonts, by their numbers. They are names of files.
    pub fonts: Vec<&'a [u8]>,
    /// Its styles.
    pub styles: Vec<Style<'a>>,
    /// Its sets of tab stops.
    pub tabs: Vec<Vec<Stop>>,
    /// Its layouts of pages.
    pub layouts: Vec<Layout>,
    /// Its headers.
    pub headers: Vec<Band<'a>>,
    /// Its footers.
    pub footers: Vec<Band<'a>>,
    /// Its text.
    pub text: Area<'a>,
    /// Whether everything was there.
    pub is_whole: bool,
}

/// A piece of text, and where it is in the file.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Area<'a> {
    /// Where it begins.
    pub place: usize,
    /// Its bytes.
    pub data: &'a [u8],
}

/// A header or a footer.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Band<'a> {
    /// That of pages with an odd number, or of all.
    pub odd: Area<'a>,
    /// That of pages with an even number. Version 1 had none of its own for them.
    pub even: Option<Area<'a>>,
}

/// A style. Lengths are in points.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Style<'a> {
    data: &'a [u8],
}

/// A tab stop.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stop {
    /// The character in the text that goes to it: 9 for one at the left of the text, 10 at its decimal sign, 11 right, 17 centred.
    pub kind: u8,
    /// Where it is, in points.
    pub place: u16,
    /// Whether there are dots before it.
    pub has_dots: bool,
}

/// What a page looks like. Lengths are in points.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Layout {
    /// A page with an even number, and one with an odd number.
    pub halves: [Half; 2],
    /// How wide the paper is.
    pub width: u16,
    /// How high it is.
    pub height: u16,
}

/// What a page has.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Half {
    /// Where the header is.
    pub header: Rect,
    /// Where the columns of text are.
    pub columns: [Rect; RECTS - 2],
    /// Where the footer is.
    pub footer: Rect,
    /// How many columns there are.
    pub count: u16,
}

/// A place on the paper.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[allow(missing_docs, reason = "their names say what they are")]
pub struct Rect {
    pub left: u16,
    pub top: u16,
    pub right: u16,
    pub bottom: u16,
}

/// A piece of the text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Code<'a> {
    /// Letters.
    Letters(&'a [u8]),
    /// A control character.
    Control(u8),
    /// A short code: mostly what letters look like from here on.
    Short(u8),
    /// A long one, with what is in it.
    Long(u8, &'a [u8]),
    /// The end of a page (13, or 14 if it was asked for), or of a column (15).
    PageEnd(u8),
    /// Something that is not known.
    Unknown,
}

/// Whether the bytes are those of a document of Tempus Word.
pub fn is_tempus_word(data: &[u8]) -> bool {
    MARKS.iter().any(|mark| data.starts_with(mark))
}

impl<'a> File<'a> {
    /// Takes the bytes of a file.
    pub fn parse(data: &'a [u8]) -> Result<File<'a>, Error> {
        if is_tempus_word(data) { Ok(File { data: data.into() }) } else { Err(Error::NotThisFormat) }
    }

    /// The bytes of the file.
    pub fn to_bytes(&self) -> &[u8] {
        &self.data
    }

    /// The same without the bytes that it was read from.
    pub fn into_owned(self) -> File<'static> {
        File { data: self.data.into_owned().into() }
    }

    /// What is in the file.
    pub fn parts(&self) -> Parts<'_> {
        let data = &self.data[..];
        let field = |(at, len): (usize, usize)| until_nul(piece(data, at, len));
        let mut parts = Parts {
            author: field(AUTHOR),
            editor: field(EDITOR),
            title: field(TITLE),
            key_words: KEY_WORDS.map(field),
            saved: piece(data, SAVED, 3).try_into().unwrap_or_default(),
            version: field(VERSION),
            // The first byte is none of the name.
            fonts: (0..FONT_COUNT).map(|n| field((FONTS + n * FONT_LEN + 1, FONT_LEN - 1))).collect(),
            is_whole: data.len() > HEAD,
            ..Parts::default()
        };
        let mut at = HEAD;
        if data.get(HAS_STYLES) == Some(&0xff) {
            let styles = piece(data, HEAD, STYLE_COUNT * STYLE_LEN);
            parts.styles = styles.as_chunks::<STYLE_LEN>().0.iter().map(|data| Style { data }).collect();
            at += STYLE_COUNT * STYLE_LEN;
        }
        let mut areas = [Area::default(); 4];
        for (area, len) in areas.iter_mut().zip(LENGTHS) {
            let len = piece(data, len, 4).try_into().map_or(0, u32::from_be_bytes) as usize;
            *area = Area { place: at, data: piece(data, at, len) };
            parts.is_whole &= area.data.len() == len;
            at = at.saturating_add(len);
        }
        parts.is_whole &= at < data.len();
        parts.text = Area { place: at, data: data.get(at..).unwrap_or_default() };
        parts.tabs = codes(areas[0], false).filter_map(|(_, code)| stops(code)).collect();
        parts.layouts = codes(areas[1], false).filter_map(|(_, code)| Layout::parse(code)).collect();
        parts.headers = bands(areas[2]);
        parts.footers = bands(areas[3]);
        parts
    }
}

impl<'a> Style<'a> {
    fn is_on(&self, at: usize) -> bool {
        self.data[at] == 0xff
    }

    fn word(&self, at: usize) -> u16 {
        word(self.data, at)
    }

    /// Its name, or else its short one.
    pub fn name(&self) -> &'a [u8] {
        Some(until_nul(&self.data[14..54]))
            .filter(|name| !name.is_empty())
            .unwrap_or(until_nul(&self.data[..4]))
    }

    /// The number of its tab stops, counted from 0.
    pub fn tabs(&self) -> Option<usize> {
        usize::from(self.data[8]).checked_sub(1)
    }

    /// What the numbers before its paragraphs look like: 1 for 1, 3 for A, 5 for I.
    pub fn numbers(&self) -> u8 {
        self.data[10]
    }

    /// The short codes that say what its letters look like.
    pub fn looks(&self) -> impl Iterator<Item = u8> {
        /// Each with the place of the byte that says whether it is on.
        const LOOKS: [(usize, u8); 14] = [
            (56, 0x40),
            (57, 0x42),
            (58, 0x44),
            (59, 0x46),
            (60, 0x48),
            (61, 0x4a),
            (62, 0x4e),
            (63, 0x4c),
            (64, 0x54),
            (65, 0x55),
            (67, 0x57),
            (68, 0x58),
            (69, 0x5a),
            (70, 0x5b),
        ];
        LOOKS.into_iter().filter(|(at, _)| self.is_on(*at)).map(|(_, code)| code)
    }

    /// Its level if it is for headings, counted from 0.
    pub fn heading(&self) -> Option<u8> {
        self.is_on(71).then_some(self.data[72])
    }

    /// Where the first line begins and where the others do, and how much is free at the right of them.
    pub fn indents(&self) -> [u16; 3] {
        [74, 76, 78].map(|at| self.word(at))
    }

    /// How high a line is, and how high the last one is. For 0 it is as the font has it.
    pub fn heights(&self) -> [u16; 2] {
        [82, 84].map(|at| self.word(at))
    }

    /// The name of its font. If it is empty, that is the first one of the file.
    pub fn font(&self) -> &'a [u8] {
        until_nul(&self.data[86..99])
    }

    /// Along which edge its lines are: 0 the left one, 1 both, 2 the right one, 3 neither, 5 the outer one of the page.
    pub fn alignment(&self) -> u8 {
        self.data[100]
    }

    /// Whether left and right change places on pages with an odd number.
    pub fn is_mirrored(&self) -> bool {
        self.data[105] == 2
    }
}

impl Layout {
    fn parse(code: Code<'_>) -> Option<Layout> {
        let Code::Long(LAYOUT, data) = code else { return None };
        // How many columns there are stands behind the rectangles.
        let half = |n: usize| {
            let rect = |at: usize| {
                let corner = |k: usize| word(data, (n * HALF + at * RECT + k) * 2);
                Rect { left: corner(0), top: corner(1), right: corner(2), bottom: corner(5) }
            };
            Half {
                header: rect(0),
                columns: std::array::from_fn(|column| rect(column + 1)),
                footer: rect(RECTS - 1),
                count: word(data, (n * HALF + RECTS * RECT) * 2),
            }
        };
        Some(Layout {
            halves: [half(0), half(1)],
            width: word(data, (2 * HALF + 1) * 2),
            height: word(data, (2 * HALF + 2) * 2),
        })
    }
}

/// The tab stops of a set, if the code is one. A stop of the kind 0 ends them.
fn stops(code: Code<'_>) -> Option<Vec<Stop>> {
    let Code::Long(TABS, [ARE_STOPS, stops @ ..]) = code else { return None };
    let stop = |data: &[u8; 5]| {
        let place = word(data, 3);
        Stop { kind: data[0], place: place & 0x3fff, has_dots: place & 0x4000 != 0 }
    };
    Some(stops.as_chunks().0.iter().take_while(|data| data[0] != 0).map(stop).collect())
}

/// The headers or footers. Each is as a page of text, or as two of them: the end of the first is then as if the text went on.
fn bands(area: Area<'_>) -> Vec<Band<'_>> {
    let mut bands = Vec::new();
    let mut from = 0;
    let mut odd = None;
    for (place, code) in codes(area, false) {
        let Code::PageEnd(kind @ (13 | 14)) = code else { continue };
        let end = place - area.place;
        let page = Area { place: area.place + from, data: &area.data[from..end] };
        from = end + 2;
        if kind == 13 && odd.is_none() {
            odd = Some(page);
        } else {
            bands.push(match odd.take() {
                Some(odd) => Band { odd, even: Some(page) },
                None => Band { odd: page, even: None },
            });
        }
    }
    bands.extend(odd.map(|odd| Band { odd, even: None }));
    bands
}

/// The pieces of a text, each with where it is in the file. In the text of the file something stands before each page that is no text.
pub fn codes(area: Area<'_>, has_pages: bool) -> impl Iterator<Item = (usize, Code<'_>)> {
    let mut at = if has_pages { PAGE_HEAD } else { 0 };
    std::iter::from_fn(move || {
        let place = area.place + at;
        let rest = area.data.get(at..)?;
        let (code, len) = match rest {
            [] => return None,
            [ESCAPE, ESCAPE, ..] => match long(rest) {
                Some((code, len)) => (code, len),
                None => (Code::Unknown, 2),
            },
            [ESCAPE, code @ 0x20..=0xff, ..] => (Code::Short(*code), 2),
            [ESCAPE, ..] => (Code::Unknown, 1),
            [PAGE_END, kind @ (13 | 14), ..] if has_pages => (Code::PageEnd(*kind), 2 + PAGE_HEAD),
            [PAGE_END, kind @ 13..=15, ..] => (Code::PageEnd(*kind), 2),
            [control @ 0..=0x1f, ..] => (Code::Control(*control), 1),
            _ => {
                let len = rest.iter().take_while(|&&byte| byte >= 0x20).count();
                (Code::Letters(&rest[..len]), len)
            }
        };
        at += len;
        Some((place, code))
    })
}

/// A long code: its length without its first two and last two bytes, its kind, and what is in it.
fn long(data: &[u8]) -> Option<(Code<'_>, usize)> {
    let len = usize::from(u16::from_be_bytes([*data.get(2)?, *data.get(3)?]));
    let inner = data.get(4..2 + len)?;
    let (kind, inner) = inner.split_first()?;
    data[2 + len..].starts_with(&[ESCAPE, CLOSE]).then_some((Code::Long(*kind, inner), 4 + len))
}

fn piece(data: &[u8], at: usize, len: usize) -> &[u8] {
    let rest = data.get(at..).unwrap_or_default();
    &rest[..len.min(rest.len())]
}

fn until_nul(data: &[u8]) -> &[u8] {
    data.split(|&byte| byte == 0).next().unwrap_or_default()
}

/// A number of two bytes, the high one first; 0 if it is not there.
pub(crate) fn word(data: &[u8], at: usize) -> u16 {
    data.get(at..).and_then(|rest| rest.first_chunk()).map_or(0, |bytes| u16::from_be_bytes(*bytes))
}
