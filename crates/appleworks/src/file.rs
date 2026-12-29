//! The head of a file and its records: one for each line, and one for each option between them.

use std::borrow::Cow;

use docmeleon_core::Error;

/// How long the head is.
const HEAD: usize = 300;
/// The mark, the only one there is, and the tab stops behind it, a letter for each place of a line.
const MARK: (usize, u8) = (4, b'O');
const TABS: usize = 5;
/// One less than there is room for: what stands in the last place is not always one.
const TAB_COUNT: usize = 79;
/// What stands for a tab stop in files of the French program, where others have `|`: that is a letter there.
const FRENCH_TAB: u8 = b'!';
/// The margin that lines on the screen do not have, in tenths of an inch.
const LEAST_MARGIN: usize = 91;
/// The version that a program must have to read the file, times ten, or zero.
const VERSION: usize = 183;

/// What the second byte of a record says: a line without text, options from here on, and the end.
const RETURN: u8 = 0xd0;
const END: u8 = 0xff;
/// In the place of a line's first column: it is no text but the tab stops from here on.
const RULER: u8 = 0xff;

/// A file, of which only the head and the first record have been looked at.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct File<'a> {
    data: Cow<'a, [u8]>,
}

/// Whether a file is a word processor document of AppleWorks: it has its one mark, behind that nothing but tab stops, and then a record.
pub fn is_appleworks(data: &[u8]) -> bool {
    let Some(tabs) = data.get(TABS..TABS + TAB_COUNT) else { return false };
    data[MARK.0] == MARK.1
        && tabs.iter().all(|tab| b"=|!<^>.".contains(tab))
        && data.get(first(data) + 1).is_some_and(|&kind| kind == 0 || kind >= RETURN)
}

/// Where the first record is. In a file of version 3 something stands before it that means nothing.
fn first(data: &[u8]) -> usize {
    if data.get(VERSION).is_some_and(|&version| version != 0) { HEAD + 2 } else { HEAD }
}

impl<'a> File<'a> {
    /// Takes a file, and looks whether it is one of AppleWorks.
    pub fn parse(data: &'a [u8]) -> Result<File<'a>, Error> {
        if is_appleworks(data) { Ok(File { data: Cow::Borrowed(data) }) } else { Err(Error::NotThisFormat) }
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

    /// The tab stops that hold at the start.
    pub(crate) fn tabs(&self) -> &[u8] {
        &self.data[TABS..TABS + TAB_COUNT]
    }

    /// Whether the French program made the file.
    pub(crate) fn is_french(&self) -> bool {
        self.tabs().contains(&FRENCH_TAB)
    }

    /// The margin that lines on the screen do not have, in tenths of an inch.
    pub(crate) fn least_margin(&self) -> u8 {
        self.data[LEAST_MARGIN]
    }

    pub(crate) fn records(&self) -> Records<'_> {
        Records { data: &self.data, at: first(&self.data), is_done: false }
    }
}

/// Whether a line of text is here for sure: both of its lengths are the same, and a record follows.
fn starts_line(data: &[u8]) -> bool {
    let &[len, 0, column, rest_of_line, ..] = data else { return false };
    column < 80
        && len == (rest_of_line & 0x7f) + 2
        && data.get(3 + usize::from(len)).is_some_and(|&kind| kind == 0 || kind >= RETURN)
}

/// Goes through the records of a file, each with its place.
pub(crate) struct Records<'a> {
    data: &'a [u8],
    at: usize,
    is_done: bool,
}

/// What a record is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Record<'a> {
    /// A line of text, or the last part of one: whether a paragraph ends with it, and its letters.
    Line { is_last: bool, text: &'a [u8] },
    /// The tab stops from here on.
    Ruler(&'a [u8]),
    /// The end of a paragraph without text on its last line.
    Return,
    /// An option: which one, and a number.
    Option(u8, u8),
    /// The file ends too early, or something here is no record. The next line that is one follows.
    Damage,
}

impl<'a> Iterator for Records<'a> {
    type Item = (usize, Record<'a>);

    fn next(&mut self) -> Option<(usize, Record<'a>)> {
        if self.is_done {
            return None;
        }
        let start = self.at;
        let rest = self.data.get(start..).unwrap_or_default();
        let (len, record) = match *rest {
            [_, END, ..] => {
                self.is_done = true;
                return None;
            }
            [_, RETURN, ..] => (2, Record::Return),
            [number, kind, ..] if kind > RETURN => (2, Record::Option(kind, number)),
            [len, 0, column, rest_of_line, ref text @ ..] if len >= 2 => {
                let whole = text.get(..usize::from(len) - 2);
                let text = whole.unwrap_or(text);
                // What the file does not have any more is told with the next record.
                let record = if column == RULER {
                    Record::Ruler(text)
                } else {
                    let len = usize::from(rest_of_line & 0x7f).min(text.len());
                    Record::Line { is_last: rest_of_line & 0x80 != 0, text: &text[..len] }
                };
                (2 + usize::from(len), record)
            }
            _ => {
                let next = (1..rest.len()).find(|&at| starts_line(&rest[at..]));
                self.is_done = next.is_none();
                (next.unwrap_or(0), Record::Damage)
            }
        };
        self.at = start + len;
        Some((start, record))
    }
}
