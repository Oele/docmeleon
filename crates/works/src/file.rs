//! What a file of Works is, and what is in a document of it.

use std::borrow::Cow;
use std::sync::Arc;

use docmeleon_core::{Budget, Error, Length, Limits, Rgb};
use docmeleon_packing::ole::{self, Ole};
use docmeleon_text::{Alignment, Page, TabKind};

use crate::bytes::{long, signed, word};
use crate::{chunks, records};

/// Which program a file is of.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Version {
    /// Works 1: 4 in the file.
    One,
    /// Works 2: 8 in the file.
    Two,
    /// Works 3: 9 in the file.
    Three,
    /// Works 4: an OLE file, with 11 in what is not a text.
    Four,
}

/// What a file was made with: Works is several programs in one.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
    /// The word processor.
    Text,
    /// The database.
    Database,
    /// The spreadsheet, also with charts.
    Spreadsheet,
    /// The drawing program of versions 3 and 4.
    Drawing,
}

/// A text document of Works.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct File<'a> {
    data: Cow<'a, [u8]>,
    version: Version,
}

/// What is in a document.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Parts {
    /// The paper, the margins, and where the header and the footer stand.
    pub page: Page,
    /// How far tab stops are from each other where a ruler has none.
    pub default_tab: Length,
    /// The text.
    pub main: Story,
    /// What stands above it on each page.
    pub header: Option<Story>,
    /// What stands below it.
    pub footer: Option<Story>,
    /// How many parts were not whole, or not known.
    pub damaged: usize,
}

/// A text, and what is drawn on it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Story {
    /// Its paragraphs.
    pub paragraphs: Vec<Paragraph>,
    /// What stands on the page and not in a line, in the order of the paragraphs that it is beside.
    pub placed: Vec<Placed>,
}

/// A paragraph.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Paragraph {
    /// How it stands.
    pub ruler: Arc<Ruler>,
    /// It starts on a new page, because the user said so.
    pub new_page: bool,
    /// What is in it.
    pub pieces: Vec<Piece>,
    /// How its end looks, and with that an empty one.
    pub end: Look,
}

/// Something in a paragraph.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Piece {
    /// How it looks.
    pub look: Look,
    /// What it is.
    pub content: Content,
}

/// What can be in a paragraph.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Content {
    /// Characters in Mac OS Roman, also tabs.
    Text(Vec<u8>),
    /// The number of the page.
    PageNumber,
    /// The date.
    Date,
    /// The time.
    Time,
    /// The name of the document.
    Title,
    /// The mark of a footnote. Where its text is, is not known.
    Note,
    /// The place of a field of a database in a form letter. Both names are in Mac OS Roman.
    Merge {
        /// The name of the database.
        database: Vec<u8>,
        /// The name of the field.
        field: Vec<u8>,
    },
    /// What comes next starts on a new page.
    PageBreak,
    /// Something else that Works fills in itself, with its number.
    Other(u16),
}

/// How paragraphs stand. Lengths are in points.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Ruler {
    /// How the lines stand between their ends.
    pub alignment: Alignment,
    /// The height of lines, in half ones: 2, 3 or 4.
    pub spacing: u8,
    /// Where lines start, from the left margin.
    pub left: i16,
    /// Where the first line starts, from the left margin.
    pub first: i16,
    /// Where lines end.
    pub right: Right,
    /// The tab stops, in the order of the file.
    pub tabs: Vec<Tab>,
}

/// Where lines end, in points.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Right {
    /// So far from the left margin, in versions 1 to 3.
    FromLeft(i16),
    /// So far from the right margin, in version 4.
    FromRight(i16),
}

impl Default for Right {
    fn default() -> Right {
        Right::FromRight(0)
    }
}

/// A tab stop.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Tab {
    /// How many points from the left margin.
    pub at: u16,
    /// What stands at it.
    pub kind: TabKind,
}

/// How characters look.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Look {
    /// The font.
    pub font: Font,
    /// In points.
    pub size: u16,
    /// 1 bold, 2 italic, 4 underline, 8 outline, 16 shadow, 32 superscript, 64 subscript, 128 close together, 256 far
    /// apart.
    pub style: u16,
    /// The colour, which only text in a drawing has.
    pub color: Rgb,
}

impl Default for Look {
    /// That of text that says nothing: Geneva 12.
    fn default() -> Look {
        Look { font: Font { number: 3, name: None }, size: 12, style: 0, color: Rgb::BLACK }
    }
}

/// A font.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct Font {
    /// Its number on the Macintosh that the file was made on.
    pub number: u16,
    /// Its name, which only version 4 says.
    pub name: Option<Arc<str>>,
}

/// Something that stands on the page and not in a line.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Placed {
    /// The number of the paragraph that it is beside.
    pub beside: usize,
    /// How many points it is from the left margin.
    pub left: i32,
    /// How wide and how high it is, in points.
    pub size: [i32; 2],
    /// What it is.
    pub thing: Thing,
}

/// What can stand on a page.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Thing {
    /// A QuickDraw picture, without the 512 bytes that a file of its own would have before it.
    Picture(Arc<[u8]>),
    /// A box with a text.
    Text(Vec<Paragraph>),
    /// A line, a rectangle or the like, by its number: 0 a line, 1 a rectangle, 2 one with round corners, 3 an ellipse, 4 an
    /// arc, 5 a line with corners. One that is a picture has 7.
    Shape(u16),
}

/// The kinds of a file by their numbers.
fn kind_of(number: u16) -> Option<Kind> {
    match number {
        1 => Some(Kind::Text),
        2 => Some(Kind::Database),
        3 => Some(Kind::Spreadsheet),
        12 => Some(Kind::Drawing),
        _ => None,
    }
}

/// Which version of Works for the Macintosh made these bytes, and with which of its programs. `None` if it was none.
pub fn kind(data: &[u8]) -> Option<(Version, Kind)> {
    if ole::is_ole(data) {
        return new_kind(data);
    }
    let version = match long(data, 0)? {
        4 => Version::One,
        8 => Version::Two,
        9 => Version::Three,
        _ => return None,
    };
    // Where the window was on the screen.
    let [top, left, bottom, right] = [4, 6, 8, 10].map(|at| signed(data, at));
    let kind = kind_of(word(data, 16)?)?;
    // A text starts with a record, or in version 3 with the header.
    let starts = match (data.get(32)?, data.get(24)?) {
        (0, 1..) if version == Version::Three => true,
        (1..=3, _) => true,
        (record, _) => record & 7 == 0,
    };
    let is_ours = kind != Kind::Text || starts && long(data, 12) == Some(0);
    (is_ours && top? <= bottom? && left? <= right?).then_some((version, kind))
}

/// The stream of version 4 that the text or the cells are in.
pub(crate) const MAIN: &str = "MN0";

fn new_kind(data: &[u8]) -> Option<(Version, Kind)> {
    let mut budget = Budget::new(&Limits::default());
    let ole = Ole::open(data, &mut budget).ok()?;
    if !ole.has(MAIN) {
        return None;
    }
    let main = ole.stream(MAIN, &mut budget).ok()??.data;
    if main.starts_with(chunks::MARK) {
        return Some((Version::Four, Kind::Text));
    }
    // The others are as in version 3, with a number of their own.
    let kind = kind_of(word(&main, 16)?)?;
    (long(&main, 0) == Some(11) && kind != Kind::Text).then_some((Version::Four, kind))
}

/// Whether these bytes are a file of Works for the Macintosh, also a spreadsheet, a database or a drawing.
pub fn is_works(data: &[u8]) -> bool {
    kind(data).is_some()
}

impl<'a> File<'a> {
    /// Takes the bytes of a data fork for a text document. The other kinds of files give
    /// [`Error::NoText`].
    pub fn parse(data: &'a [u8]) -> Result<File<'a>, Error> {
        match kind(data) {
            Some((version, Kind::Text)) => Ok(File { data: Cow::Borrowed(data), version }),
            Some(_) => Err(Error::NoText),
            None => Err(Error::NotThisFormat),
        }
    }

    /// The bytes of the file.
    pub fn to_bytes(&self) -> Vec<u8> {
        self.data.to_vec()
    }

    /// Which program it is of.
    pub fn version(&self) -> Version {
        self.version
    }

    /// What is in it.
    pub fn parts(&self, limits: &Limits) -> Result<Parts, Error> {
        self.parts_within(&mut Budget::new(limits))
    }

    pub(crate) fn parts_within(&self, budget: &mut Budget) -> Result<Parts, Error> {
        match self.version {
            Version::Four => chunks::parts(&self.data, budget),
            version => records::parts(&self.data, version, budget),
        }
    }
}

/// A tab stop of a ruler: its kind in the two upper bits, and its place.
pub(crate) fn tab(stop: u16) -> Tab {
    let kind = [TabKind::Left, TabKind::Decimal, TabKind::Right, TabKind::Center][usize::from(stop >> 14)];
    Tab { at: stop & 0x3fff, kind }
}

impl Paragraph {
    /// Adds something at the end.
    pub(crate) fn push(&mut self, look: &Look, content: Content, budget: &mut Budget) -> Result<(), Error> {
        budget.memory(size_of::<Piece>())?;
        self.pieces.push(Piece { look: look.clone(), content });
        Ok(())
    }

    /// Adds characters at the end.
    pub(crate) fn text(&mut self, look: &Look, text: &[u8], budget: &mut Budget) -> Result<(), Error> {
        budget.memory(text.len())?;
        if text.is_empty() {
            return Ok(());
        }
        if let Some(Piece { look: last, content: Content::Text(before) }) = self.pieces.last_mut()
            && last == look
        {
            before.extend(text);
            return Ok(());
        }
        self.push(look, Content::Text(text.to_vec()), budget)
    }
}

/// How far a header or a footer of this height is from the edge of the paper: between the two there are five points. So it is in
/// all files of version 4 that have one.
pub(crate) fn beside_text(margin: Length, height: Length) -> Length {
    (margin - Length::points(5) - height).clamp(Length::ZERO, margin.max(Length::ZERO))
}
