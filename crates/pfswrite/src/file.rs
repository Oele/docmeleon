//! The head of a file.

use std::borrow::Cow;

use docmeleon_core::Error;

/// A file, of which only the head has been looked at.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct File<'a> {
    data: Cow<'a, [u8]>,
    edition: Edition,
}

/// Which program wrote a file, as far as the file says.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Edition {
    /// PFS:Write.
    Write,
    /// IBM Writing Assistant.
    WritingAssistant,
    /// Those that call themselves `TYPE` with a number, from 2 to 4: Professional Write, and maybe the last ones of PFS:Write.
    Professional(u8),
    /// A later one, `TYPE 5`, which counts in hundredths of an inch.
    Fine,
    /// First Choice 1 and 2.
    Choice,
    /// First Choice 3.
    Choice3,
}

impl Edition {
    pub(crate) fn is_choice(self) -> bool {
        matches!(self, Edition::Choice | Edition::Choice3)
    }
}

/// Where the text begins in a file of the first family, with the byte that says so.
const TEXT: usize = 0x400;
const START: u8 = 0x0c;
/// The name of the program and its version, each with its length before it.
const NAME: usize = 0x280;
const VERSION: usize = 0x288;
/// Where the text of First Choice begins.
const CHOICE_TEXT: usize = 0x200;

/// What the head of a file is one of.
enum Head {
    Document(Edition),
    /// A database of First Choice.
    Database,
}

fn head(data: &[u8]) -> Option<Head> {
    let at = |from: usize, len: usize| data.get(from..from + len);
    if at(8, 8) == Some(b"\x0cGERBILD") {
        return match (at(16, 2)?, data.len()) {
            ([b'B', _], _) => Some(Head::Database),
            (b"OC", CHOICE_TEXT..) if at(18, 1) == Some(b"3") => Some(Head::Document(Edition::Choice3)),
            (b"OC", CHOICE_TEXT..) => Some(Head::Document(Edition::Choice)),
            _ => None,
        };
    }
    let name = at(NAME + 1, 6)?;
    let is_version = |text: &[u8]| matches!(text, [4, a, b'.', b, c] if [a, b, c].iter().all(|digit| digit.is_ascii_digit()));
    if data[NAME] != 6 || !is_version(at(VERSION, 5)?) || *data.get(TEXT)? != START {
        return None;
    }
    Some(Head::Document(match name {
        b"WRD PC" => Edition::Write,
        b"IBM   " => Edition::WritingAssistant,
        b"TYPE 5" => Edition::Fine,
        [b'T', b'Y', b'P', b'E', b' ', number @ b'2'..=b'4'] => Edition::Professional(number - b'0'),
        _ => return None,
    }))
}

/// Whether a file was written by one of these programs.
pub fn is_pfswrite(data: &[u8]) -> bool {
    head(data).is_some()
}

impl<'a> File<'a> {
    /// Takes a file, and looks whether it is a document of one of these programs.
    pub fn parse(data: &'a [u8]) -> Result<File<'a>, Error> {
        match head(data) {
            Some(Head::Document(edition)) => Ok(File { data: Cow::Borrowed(data), edition }),
            Some(Head::Database) => Err(Error::NoText),
            None => Err(Error::NotThisFormat),
        }
    }

    /// The bytes of the file.
    pub fn to_bytes(&self) -> Vec<u8> {
        self.data.to_vec()
    }

    /// The file with bytes of its own.
    pub fn into_owned(self) -> File<'static> {
        File { data: Cow::Owned(self.data.into_owned()), edition: self.edition }
    }

    /// Which program wrote it.
    pub fn edition(&self) -> Edition {
        self.edition
    }

    /// The text, and where in the file it begins.
    pub(crate) fn text(&self) -> (&[u8], usize) {
        let from = if self.edition.is_choice() { CHOICE_TEXT } else { TEXT + 1 };
        (self.data.get(from..).unwrap_or_default(), from)
    }

    /// How many bytes the text should have with the one that ends it.
    pub(crate) fn len(&self) -> usize {
        let len = |at: usize| usize::from(self.word(at));
        // The first family counts the byte before the text as well.
        if self.edition.is_choice() { len(4) + 1 } else { len(8).saturating_sub(1) }
    }

    /// The head is longer than all that is asked of it.
    fn word(&self, at: usize) -> u16 {
        let byte = |at: usize| self.data.get(at).copied().unwrap_or(0);
        u16::from_le_bytes([byte(at), byte(at + 1)])
    }

    /// How many lines a page has, and how many of them are free at its top and its bottom.
    pub(crate) fn page(&self) -> [u16; 3] {
        if self.edition.is_choice() {
            [self.word(0x1a), self.word(0x16), self.word(0x18)]
        } else {
            [self.word(0), self.word(2), self.word(4)]
        }
    }

    /// The columns of the first and the last letter on a line.
    pub(crate) fn columns(&self) -> [u16; 2] {
        match self.edition {
            Edition::Choice | Edition::Choice3 => [self.word(0), self.word(2)],
            // The ruler in the text counts here.
            Edition::Fine => [10, 70],
            _ => [self.word(0x0a), self.word(0x0c)],
        }
    }

    /// The lines of the header or the footer, and where they are in the file.
    pub(crate) fn band(&self, is_footer: bool) -> [(&[u8], usize); 2] {
        let part = |from: usize, len: usize| (self.data.get(from..from + len).unwrap_or_default(), from);
        match (self.edition.is_choice(), is_footer) {
            (false, false) => [part(0x149, 74), part(0x193, 81)],
            (false, true) => [part(0x1e5, 74), part(0x22f, 81)],
            // The length is before the text, which has a zero behind it.
            (true, false) => [part(0x1d, 81), part(0x6f, 81)],
            (true, true) => [part(0xc1, 81), part(0x113, 81)],
        }
    }

    /// Where the header or the footer of First Choice stands: `L`, `C` or `R`.
    pub(crate) fn band_place(&self, is_footer: bool) -> u8 {
        let at = 0x164 + usize::from(is_footer);
        if self.edition.is_choice() { self.data.get(at).copied().unwrap_or(b'C') } else { b'C' }
    }

    /// What the writer noted of the document.
    pub(crate) fn description(&self) -> &[u8] {
        const AT: usize = 0x35c;
        if self.edition.is_choice() {
            return &[];
        }
        let len = self.data.get(AT).map_or(0, |&len| usize::from(len));
        self.data.get(AT + 1..AT + 1 + len).filter(|_| len <= 40).unwrap_or_default()
    }
}
