//! The lines of a file: commands and text.

use std::borrow::Cow;

use docmeleon_core::Error;

/// A file, of which only the first line has been looked at.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct File<'a> {
    data: Cow<'a, [u8]>,
}

/// What ends a line before the line feed if the program ended it, and not the writer.
const SOFT: u8 = 0x8d;
/// What ends a text of DOS.
const END: u8 = 0x1a;
/// A space where no line ends.
pub(crate) const HARD_SPACE: u8 = 0xfe;

/// Whether a file is a document of Text602: it begins by saying in which set its letters are.
pub fn is_text602(data: &[u8]) -> bool {
    matches!(data, [b'@', b'C', b'T', b' ', b'0'..=b'9', b'\r' | b'\n' | b' ', ..])
}

impl<'a> File<'a> {
    /// Takes a file, and looks whether it is one of Text602.
    pub fn parse(data: &'a [u8]) -> Result<File<'a>, Error> {
        if is_text602(data) { Ok(File { data: Cow::Borrowed(data) }) } else { Err(Error::NotThisFormat) }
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

    /// Its lines, up to the end of the text.
    pub(crate) fn lines(&self) -> Lines<'_> {
        let len = self.data.iter().position(|&byte| byte == END).unwrap_or(self.data.len());
        Lines { data: &self.data[..len], at: 0 }
    }

    /// Whether there is something behind the end of the text.
    pub(crate) fn has_more(&self) -> bool {
        let mut rest = self.data.iter().skip_while(|byte| **byte != END);
        rest.any(|byte| !matches!(byte, &END | 0 | b'\r' | b'\n' | b' '))
    }
}

/// Goes through the lines of a file.
pub(crate) struct Lines<'a> {
    data: &'a [u8],
    at: usize,
}

/// A line without its end.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Line<'a> {
    pub(crate) place: usize,
    pub(crate) bytes: &'a [u8],
    /// The program ended it, for the next word did not fit.
    pub(crate) is_soft: bool,
}

impl<'a> Iterator for Lines<'a> {
    type Item = Line<'a>;

    fn next(&mut self) -> Option<Line<'a>> {
        let place = self.at;
        let rest = self.data.get(place..).filter(|rest| !rest.is_empty())?;
        let len = rest.iter().position(|&byte| byte == b'\n');
        self.at = place + len.map_or(rest.len(), |len| len + 1);
        let bytes = &rest[..len.unwrap_or(rest.len())];
        let bytes = &bytes[..bytes.iter().rposition(|&byte| byte != b'\r').map_or(0, |last| last + 1)];
        Some(match (bytes, len) {
            ([bytes @ .., SOFT], Some(_)) => Line { place, bytes, is_soft: true },
            _ => Line { place, bytes, is_soft: false },
        })
    }
}

/// What a line with a command says.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Command<'a> {
    /// The set of the letters.
    Set(Option<u32>),
    /// The columns of the first and the last letter on a line.
    Left(Option<u32>),
    Right(Option<u32>),
    /// Where tabs go: a `T` for each stop.
    Tabs(&'a [u8]),
    /// How many lines go to an inch.
    LineHeight(Option<u32>),
    /// In lines: the page, what is free above and below, and how far the header and the footer are from the text.
    Length(Option<u32>),
    Top(Option<u32>),
    Bottom(Option<u32>),
    HeadMargin(Option<u32>),
    FootMargin(Option<u32>),
    /// How many columns the text is from the left edge of the paper.
    Offset(Option<u32>),
    Header(&'a [u8]),
    Footer(&'a [u8]),
    /// The number of the page.
    Number(Option<u32>),
    /// A new page starts.
    NewPage,
    /// A new page starts if so many lines do not go on this one.
    Together(Option<u32>),
    /// The next line is the name of a chapter.
    Chapter,
    /// A word for the index.
    Index,
    /// How the program was set, and that it does not number pages by itself.
    Setting,
}

impl<'a> Command<'a> {
    /// The command in a line, if it has one.
    pub(crate) fn of(line: &'a [u8]) -> Option<Command<'a>> {
        let [b'@' | b'.', a, b, rest @ ..] = line else { return None };
        let rest = match rest {
            [] => rest,
            [b' ' | HARD_SPACE, rest @ ..] => rest,
            _ => return None,
        };
        let number = || {
            let digits = rest.iter().skip_while(|byte| matches!(**byte, b' ' | HARD_SPACE));
            let digits = digits.take_while(|byte| byte.is_ascii_digit()).take(5);
            digits.fold(None, |all, digit| Some(all.unwrap_or(0) * 10 + u32::from(digit - b'0')))
        };
        Some(match [*a, *b] {
            [b'C', b'T'] => Command::Set(number()),
            [b'L', b'M'] => Command::Left(number()),
            [b'R', b'M'] => Command::Right(number()),
            [b'T', b'B'] => Command::Tabs(rest),
            [b'L', b'H'] => Command::LineHeight(number()),
            [b'P', b'L'] => Command::Length(number()),
            [b'M', b'T'] => Command::Top(number()),
            [b'M', b'B'] => Command::Bottom(number()),
            [b'H', b'M'] => Command::HeadMargin(number()),
            [b'F', b'M'] => Command::FootMargin(number()),
            [b'P', b'O'] => Command::Offset(number()),
            // A dot can have hard spaces only: they place the text.
            [b'H', b'E'] => Command::Header(rest),
            [b'F', b'O'] => Command::Footer(rest),
            [b'P', b'N'] => Command::Number(number()),
            [b'P', b'A'] => Command::NewPage,
            [b'C', b'P'] => Command::Together(number()),
            [b'K', b'P'] => Command::Chapter,
            [b'I', b'X'] => Command::Index,
            [b'O', b'P'] | [b'S', b'T'] => Command::Setting,
            _ => return None,
        })
    }
}
