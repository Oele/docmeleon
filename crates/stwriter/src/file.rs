//! The parts of a file, and the codes in its text.

use std::borrow::Cow;

use docmeleon_core::Error;

/// What files begin with: what the program asks its user to do if the file is opened on the desktop.
const MARK: &[u8] = b"Do Run Run STWRITER.PRG\0";
/// Tab stops: a bit for each column of the screen.
const TABS: usize = 10;
/// Where the text begins.
pub(crate) const HEAD: usize = MARK.len() + TABS;

/// Bytes that end a line, or begin and end what is sent to the printer as it is.
const RETURN: u8 = 0;
const DIRECT: u8 = 0x18;

/// A document of ST Writer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct File<'a> {
    data: Cow<'a, [u8]>,
}

/// A piece of the text. A number is none if none was typed behind the command.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Code<'a> {
    /// Letters of the Atari ST.
    Letters(&'a [u8]),
    /// The end of a line that somebody typed.
    Return,
    /// How the text is to be printed from here on.
    Set(Setting, Option<i32>),
    /// The line is in the middle; with two of these it is at the right.
    Center,
    /// The start of a paragraph.
    Paragraph,
    /// A new page. With a number: only if there is no room for so many lines.
    NewPage(Option<i32>),
    /// The line is one of the header.
    Header,
    /// The line is one of the footer.
    Footer,
    /// The number of the page. If it is negative, what is at the right in headers and footers is at the left on every other page.
    PageNumber(Option<i32>),
    /// A heading of this level from 1 on, which gets a number; 0 is none, but lets the numbers begin again.
    Heading(Option<i32>),
    /// A remark that is not printed, up to the end of the line and with it.
    Comment(&'a [u8]),
    /// The name of a file that is printed after this one, up to the end of the line and with it.
    Chain(&'a [u8]),
    /// The number of a character that is sent to the printer.
    Printer(Option<i32>),
    /// Characters that are sent to the printer.
    Direct(&'a [u8]),
    /// The printer waits for a new sheet after each page.
    Wait,
    /// One of the two ends of a block that was marked.
    BlockMark,
    /// Half a line up.
    Up,
    /// Half a line down.
    Down,
    /// Underlined, or no longer.
    Underline,
    /// Letters that are twice as wide, or no longer.
    Wide,
    /// Something is filled in here when the text is printed.
    Blank,
    /// The mark that other systems have at the end of a text.
    End,
}

/// What a command with a number sets. Lengths down the page are in half lines, of which there are 12 to the inch, and those along
/// a line in letters.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Setting {
    /// The bottom margin.
    Bottom,
    /// From the last line of a paragraph to the first one of the next.
    Between,
    /// How letters look: the sum of 1 for bold, 2 for condensed, 4 for italic and 8 for elite.
    Style,
    /// The indent of the first line of a paragraph. If it is negative, that of the other lines.
    Indent,
    /// 1 if lines are filled.
    Justify,
    /// Where lines begin and end, from the left edge of the paper.
    Left,
    /// The same for the second column.
    SecondLeft,
    /// The same for the second column.
    SecondRight,
    /// Where lines end.
    Right,
    /// From line to line.
    Spacing,
    /// The top margin.
    Top,
    /// The height of the paper.
    Length,
}

impl Setting {
    fn of(byte: u8) -> Option<Setting> {
        Some(match byte {
            0x02 => Setting::Bottom,
            0x04 => Setting::Between,
            0x07 => Setting::Style,
            0x09 => Setting::Indent,
            0x0a => Setting::Justify,
            0x0c => Setting::Left,
            0x0d => Setting::SecondLeft,
            0x0e => Setting::SecondRight,
            0x12 => Setting::Right,
            0x13 => Setting::Spacing,
            0x14 => Setting::Top,
            0x19 => Setting::Length,
            _ => return None,
        })
    }
}

/// Whether the bytes are those of a document of ST Writer.
pub fn is_st_writer(data: &[u8]) -> bool {
    data.starts_with(MARK)
}

impl<'a> File<'a> {
    /// Takes the bytes of a file.
    pub fn parse(data: &'a [u8]) -> Result<File<'a>, Error> {
        if is_st_writer(data) { Ok(File { data: data.into() }) } else { Err(Error::NotThisFormat) }
    }

    /// The bytes of the file.
    pub fn to_bytes(&self) -> &[u8] {
        &self.data
    }

    /// The same without the bytes that it was read from.
    pub fn into_owned(self) -> File<'static> {
        File { data: self.data.into_owned().into() }
    }

    /// The columns of the tab stops on the screen, counted from 0. In the text a tab is blanks.
    pub fn tabs(&self) -> impl Iterator<Item = usize> {
        let tabs = self.data[MARK.len()..].iter().take(TABS);
        tabs.enumerate().flat_map(|(at, byte)| {
            (0..8).filter(move |bit| byte & 0x80 >> bit != 0).map(move |bit| at * 8 + bit)
        })
    }

    /// The text.
    pub fn text(&self) -> &[u8] {
        self.data.get(HEAD..).unwrap_or_default()
    }

    /// Whether the head is all there.
    pub fn is_whole(&self) -> bool {
        self.data.len() >= HEAD
    }
}

/// The pieces of a text, each with where it begins.
pub fn codes(text: &[u8]) -> impl Iterator<Item = (usize, Code<'_>)> {
    let mut at = 0;
    std::iter::from_fn(move || {
        let place = at;
        let (code, len) = first(text.get(at..)?)?;
        at += len;
        Some((place, code))
    })
}

/// The first piece of a text, and how long it is.
fn first(text: &[u8]) -> Option<(Code<'_>, usize)> {
    let (&byte, rest) = text.split_first()?;
    // Up to the end of the line and with it.
    let line = || {
        let len = rest.iter().position(|&byte| byte == RETURN);
        (&rest[..len.unwrap_or(rest.len())], 1 + len.map_or(rest.len(), |len| len + 1))
    };
    // There are nine levels of headings.
    let (number, len) = number(if byte == 0x01 { &rest[..rest.len().min(1)] } else { rest });
    // One blank behind a number belongs to it.
    let with_blank = 1 + len + usize::from(len > 0 && rest.get(len) == Some(&b' '));
    let one = |code| (code, 1);
    if let Some(setting) = Setting::of(byte) {
        // Behind a style any letter does.
        let is_style = setting == Setting::Style && rest.get(len).is_some_and(|&next| next >= b' ');
        return Some((Code::Set(setting, number), if is_style { 1 + len + 1 } else { with_blank }));
    }
    Some(match byte {
        RETURN => one(Code::Return),
        // What stands behind it is the text of the heading.
        0x01 => (Code::Heading(number), 1 + len),
        0x03 => one(Code::Center),
        0x05 => (Code::NewPage(number), with_blank),
        0x06 => one(Code::Footer),
        0x08 => one(Code::Header),
        0x0b => {
            let (comment, len) = line();
            (Code::Comment(comment), len)
        }
        0x0f => (Code::Printer(number), with_blank),
        0x10 => one(Code::Paragraph),
        0x11 => (Code::PageNumber(number), with_blank),
        0x15 => one(Code::BlockMark),
        0x16 => {
            let (name, len) = line();
            (Code::Chain(name), len)
        }
        0x17 => one(Code::Wait),
        DIRECT => {
            /// They are a few codes, not a text.
            const MOST: usize = 250;
            // Behind a backslash it does not end them.
            let is_end = |&at: &usize| rest[at] == DIRECT && (at == 0 || rest[at - 1] != b'\\');
            match (0..rest.len().min(MOST)).find(is_end) {
                Some(end) => (Code::Direct(&rest[..end]), end + 2),
                None => one(Code::Direct(&[])),
            }
        }
        0x1a => one(Code::End),
        0x1b => one(Code::Up),
        0x1c => one(Code::Down),
        0x1d => one(Code::Underline),
        0x1e => one(Code::Wide),
        0x1f => one(Code::Blank),
        _ => {
            let len = text.iter().take_while(|&&byte| byte >= b' ').count();
            (Code::Letters(&text[..len]), len)
        }
    })
}

/// A number that was typed, and how long it is.
fn number(text: &[u8]) -> (Option<i32>, usize) {
    /// More digits than any number has that the program takes.
    const DIGITS: usize = 6;
    let sign = usize::from(text.first() == Some(&b'-'));
    let digits = text[sign..].iter().take(DIGITS).take_while(|byte| byte.is_ascii_digit());
    let (value, count) =
        digits.fold((0, 0), |(value, count), digit| (value * 10 + i32::from(digit - b'0'), count + 1));
    match count {
        0 => (None, 0),
        _ => (Some(if sign == 1 { -value } else { value }), sign + count),
    }
}
