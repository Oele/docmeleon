//! The lines of a file. One that begins with the byte 1F says how the pages or the text are; the others are text.

use std::borrow::Cow;

use docmeleon_core::Error;

/// What a line begins with that is no text.
const FORMAT: u8 = 0x1f;

/// A file, of which only the first line has been looked at.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct File<'a> {
    data: Cow<'a, [u8]>,
}

/// Whether a file is a document of 1st Word: its first line says how its pages are, in digits only.
pub fn is_first_word(data: &[u8]) -> bool {
    let Some(rest) = data.strip_prefix(&[FORMAT, b'0']) else { return false };
    let digits = rest.iter().take(65).take_while(|byte| byte.is_ascii_digit()).count();
    (10..=64).contains(&digits) && matches!(rest.get(digits), Some(b'\r' | b'\n'))
}

impl<'a> File<'a> {
    /// Takes a file, and looks whether it is one of 1st Word.
    pub fn parse(data: &'a [u8]) -> Result<File<'a>, Error> {
        if is_first_word(data) { Ok(File { data: Cow::Borrowed(data) }) } else { Err(Error::NotThisFormat) }
    }

    /// The bytes of the file.
    pub fn to_bytes(&self) -> Vec<u8> {
        self.data.to_vec()
    }

    /// The file with bytes of its own.
    pub fn into_owned(self) -> File<'static> {
        File { data: Cow::Owned(self.data.into_owned()) }
    }

    pub(crate) fn data(&self) -> &[u8] {
        &self.data
    }

    /// Its lines, each with its place.
    pub(crate) fn lines(&self) -> Lines<'_> {
        // Some were padded on their way.
        let len = self.data.iter().rposition(|&byte| byte != 0).map_or(0, |last| last + 1);
        Lines { data: &self.data[..len], at: 0 }
    }

    /// Whether lines end as on the Acorn, where no carriage return is before the line feed.
    pub(crate) fn is_of_acorn(&self) -> bool {
        self.data.iter().take(66).find(|byte| matches!(byte, b'\r' | b'\n')) == Some(&b'\n')
    }
}

/// Goes through the lines of a file.
pub(crate) struct Lines<'a> {
    data: &'a [u8],
    at: usize,
}

impl<'a> Iterator for Lines<'a> {
    type Item = (usize, Line<'a>);

    fn next(&mut self) -> Option<(usize, Line<'a>)> {
        let start = self.at;
        let rest = self.data.get(start..).filter(|rest| !rest.is_empty())?;
        let is_text = rest[0] != FORMAT;
        // The byte after some codes is no end of a line, whatever it is.
        let mut end = 0;
        while let Some(byte) = rest.get(end) {
            match byte {
                b'\r' | b'\n' => break,
                // A line that says something may come right behind a text.
                &FORMAT if is_text => break,
                0x0b | 0x1b if !matches!(rest.get(end + 1), Some(b'\r' | b'\n' | &FORMAT)) => end += 2,
                _ => end += 1,
            }
        }
        let end = end.min(rest.len());
        let feed = match rest[end..] {
            [b'\r', b'\n', ..] => 2,
            [b'\r' | b'\n', ..] => 1,
            _ => 0,
        };
        self.at = start + end + feed;
        Some((start, Line::of(&rest[..end])))
    }
}

/// A line.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Line<'a> {
    /// How the pages are.
    Page(&'a [u8]),
    /// What stands above and below the text of each page: three parts with a 1F between them.
    Header(&'a [u8]),
    Footer(&'a [u8]),
    /// How wide the text below it is, with its tab stops.
    Ruler(&'a [u8]),
    /// The same for footnotes.
    NoteRuler(&'a [u8]),
    /// How footnotes stand on a page. What its digits mean is not known.
    NoteForm,
    /// A picture lies here. It is a file of its own, which is named.
    Picture,
    /// The text of a footnote starts, with its number.
    Note(&'a [u8]),
    /// It ends.
    NoteEnd,
    /// Something else.
    Other,
    Text(&'a [u8]),
}

impl<'a> Line<'a> {
    fn of(line: &'a [u8]) -> Line<'a> {
        match line {
            [FORMAT, rest @ ..] if !matches!(rest.first(), Some(1 | 2 | b'0'..=b'9' | b'A'..=b'Z')) => {
                Line::Text(rest)
            }
            [FORMAT, kind, rest @ ..] => match kind {
                b'0' => Line::Page(rest),
                // A few have the numbers themselves here.
                b'1' | 1 => Line::Header(rest),
                b'2' | 2 => Line::Footer(rest),
                b'3'..=b'9' if starts_ruler(rest) => Line::Ruler(rest),
                b'R' => Line::NoteRuler(rest),
                b'F' => Line::NoteForm,
                b'8' => Line::Picture,
                b'N' => Line::Note(rest),
                b'E' => Line::NoteEnd,
                _ => Line::Other,
            },
            text => Line::Text(text),
        }
    }
}

fn starts_ruler(line: &[u8]) -> bool {
    matches!(line.iter().find(|&&byte| byte != b' '), Some(b'[' | b'L'))
}

/// How the pages are, in half lines; there are twelve to an inch.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Page {
    /// How high the paper is.
    pub(crate) paper: u16,
    /// From its top to the header, and from there to the text.
    pub(crate) top: u16,
    pub(crate) head: u16,
    /// From the text to the end of the footer, and from there to the end of the paper.
    pub(crate) foot: u16,
    pub(crate) bottom: u16,
}

impl Page {
    /// How they are in 1st Word if nothing is said.
    pub(crate) const USUAL: Page = Page { paper: 132, top: 2, head: 6, foot: 6, bottom: 10 };

    /// No paper is higher: 22 inches.
    const HIGHEST: u16 = 264;

    /// What a line of digits says. Later versions have the same twice: in lines, and then in half ones.
    pub(crate) fn of(digits: &[u8]) -> Page {
        let of = |from: usize, len: usize, k: usize, times: u16| {
            let digits = digits.get(from + k * len..from + (k + 1) * len)?;
            Some(times * number(digits)? as u16)
        };
        let all = |from, len, times| {
            let [paper, top, head, foot, bottom] = [0, 1, 2, 3, 4].map(|k| of(from, len, k, times));
            Some(Page { paper: paper?, top: top?, head: head?, foot: foot?, bottom: bottom? })
        };
        let in_halves = if digits.len() >= 29 { all(14, 3, 1) } else { None };
        let page = in_halves.or_else(|| all(0, 2, 2)).unwrap_or(Page::USUAL);
        let Page { paper, top, head, foot, bottom } = page;
        if !(2..=Page::HIGHEST).contains(&paper) {
            Page::USUAL
        } else if top + head + foot + bottom + 2 > paper {
            // No line of text would be on it.
            Page { paper, top: 0, head: 0, foot: 0, bottom: 0 }
        } else {
            page
        }
    }
}

/// How the text below it is, up to the next ruler. Its places are counted in letters, which are all as wide.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) struct Ruler {
    /// How many letters go on a line.
    pub(crate) width: u32,
    /// The tab stops, in order.
    pub(crate) tabs: Vec<u32>,
    /// How wide letters are.
    pub(crate) pitch: Pitch,
    /// Lines end below each other, if the file says it.
    pub(crate) is_justified: Option<bool>,
}

/// How wide letters are.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Pitch {
    /// Ten to an inch.
    Pica,
    /// Twelve.
    Elite,
    /// Seventeen.
    Condensed,
    /// Five.
    Expanded,
}

/// Rulers are not wider than this. The program's own lines end at 160.
const WIDEST: usize = 400;

impl Default for Ruler {
    /// That of 1st Word: 66 letters, and a tab stop at each fifth.
    fn default() -> Ruler {
        let tabs = (1..14).map(|k| 5 * k).collect();
        Ruler { width: 66, tabs, pitch: Pitch::Pica, is_justified: None }
    }
}

impl Ruler {
    /// What a line says, if it has both ends.
    pub(crate) fn of(line: &[u8]) -> Option<Ruler> {
        let start = line.iter().position(|&byte| byte != b' ')?;
        let end = match line[start] {
            b'[' => b']',
            b'L' => b'R',
            _ => return None,
        };
        let last = line.iter().take(WIDEST).position(|&byte| byte == end)?;
        let is_tab = |at: &usize| matches!(line[*at], 0x07 | 0x7f | b'T');
        let said = &line[last + 1..];
        let digit = |at: usize| said.get(at).filter(|byte| byte.is_ascii_digit()).map(|byte| byte - b'0');
        let pitch = match digit(0) {
            Some(1) => Pitch::Elite,
            Some(2) => Pitch::Condensed,
            Some(3) => Pitch::Expanded,
            _ => Pitch::Pica,
        };
        Some(Ruler {
            width: last as u32 + 1,
            tabs: (start + 1..last).filter(is_tab).map(|at| at as u32).collect(),
            pitch,
            is_justified: digit(1).map(|digit| digit != 0),
        })
    }
}

/// The number that digits make, if there are only digits.
pub(crate) fn number(digits: &[u8]) -> Option<u32> {
    let add = |n: u32, byte: &u8| {
        let digit = byte.is_ascii_digit().then(|| u32::from(byte - b'0'))?;
        n.checked_mul(10)?.checked_add(digit)
    };
    if digits.is_empty() { None } else { digits.iter().try_fold(0, add) }
}
