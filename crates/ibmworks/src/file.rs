//! The records of a file, and the numbers in them.

use std::borrow::Cow;

use docmeleon_core::Error;

/// What a file begins with, and what says that it is of the word processor and not of another part of the program.
const START: &[u8] = b"IBM Works OS/2\0\0WP";
/// Where the title stands, and how long it can be.
const TITLE: std::ops::Range<usize> = 0x30..0x70;
/// Where the paper is, and where it is said where the fonts are.
const PAPER: usize = 0x172;
const FONTS: usize = 0x1a8;
/// How many pages the document has.
const PAGES: usize = 0x208;
/// Where the records begin.
const RECORDS: usize = 0x20a;
/// The kinds of records.
const OBJECT: i16 = -2;
const BODY: i16 = -3;
const TABLE: i16 = -5;
const HEADER: i16 = -6;
const FOOTER: i16 = -7;
/// How long the head of a paragraph is, and its tab stops, of which there are 20 at most.
const PARAGRAPH: usize = 18;
const STOPS: usize = 4 + 20 * 4;
/// How long the head of something on the page is, with all its corners.
const OUTLINE: usize = 276;
/// How long the head of a cell is, and a font.
const CELL: usize = 48;
const FONT: usize = 46;
/// Things on the page: pictures of two kinds, and text.
const BITMAP: u16 = 12;
const METAFILE: u16 = 13;
const TEXT: u16 = 14;

/// A file of the word processor.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct File<'a> {
    data: Cow<'a, [u8]>,
}

/// One of the records of a file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Record<'a> {
    /// A paragraph of the text.
    Body(Paragraph<'a>),
    /// One of the header of all pages.
    Header(Paragraph<'a>),
    /// One of the footer.
    Footer(Paragraph<'a>),
    /// Something that stands on a page or in the paragraph before it.
    Object(Object<'a>),
    /// A table on a page.
    Table(Table<'a>),
    /// From here on the file is not what it should be.
    Broken(usize),
}

/// A paragraph. Lengths are in twips.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Paragraph<'a> {
    /// Where its text begins in the file.
    pub place: usize,
    /// The right margin, if it has one of its own.
    pub right: Option<i16>,
    /// The left margin of its first line, and that of the others.
    pub left: [i16; 2],
    /// Along which edge its lines are, by number.
    pub alignment: u16,
    /// How far its lines are apart, by number.
    pub spacing: u16,
    /// Its text, with codes in it.
    pub text: &'a [u8],
    /// Its tab stops, four bytes for each; none if it has the usual ones.
    pub stops: Option<&'a [u8]>,
}

/// Something that stands on a page, or in a line.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Object<'a> {
    /// Where it begins in the file.
    pub place: usize,
    /// What it is: 12 a bitmap, 13 a metafile of OS/2, 14 a line of text, and the others are drawn.
    pub kind: u16,
    /// Whether it stands in the text of the paragraph before it, and not on a page.
    pub is_in_text: bool,
    /// The page that it is on, from 0 on.
    pub page: u16,
    /// Its edges: left, top, right, bottom, in twips from the corner of the text on the page.
    pub edges: [i32; 4],
    /// The picture's file, or the text.
    pub data: &'a [u8],
    /// The font of the text.
    pub font: Option<Font<'a>>,
}

/// A table that stands on a page.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Table<'a> {
    /// Where it begins in the file.
    pub place: usize,
    /// The page that it is on, from 0 on.
    pub page: u16,
    /// Its edges, as those of an [`Object`].
    pub edges: [i32; 4],
    /// How wide its columns are, and how high its rows, in twips.
    pub columns: Vec<i32>,
    /// How high its rows are.
    pub rows: Vec<i32>,
    /// Its cells, row by row.
    pub cells: Vec<Cell<'a>>,
}

/// A cell of a table.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Cell<'a> {
    /// The number of its font.
    pub font: u16,
    /// Where its text begins in the file.
    pub place: usize,
    /// Its text.
    pub text: &'a [u8],
}

/// A font, as the list at the end of a file has it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Font<'a> {
    /// The number that the text has for it.
    pub number: u16,
    /// Its name, with what it looks like: `Helvetica Bold`.
    pub name: &'a [u8],
    /// The size of its letters, in points.
    pub size: u16,
    /// Bits: 0x10 underlined.
    pub look: u16,
}

/// Whether the bytes are those of a document of IBM Works for OS/2.
pub fn is_ibm_works(data: &[u8]) -> bool {
    data.starts_with(START)
}

impl<'a> File<'a> {
    /// Takes the bytes of a file.
    pub fn parse(data: &'a [u8]) -> Result<File<'a>, Error> {
        if is_ibm_works(data) { Ok(File { data: data.into() }) } else { Err(Error::NotThisFormat) }
    }

    /// The bytes of the file.
    pub fn to_bytes(&self) -> &[u8] {
        &self.data
    }

    /// The same without the bytes that it was read from.
    pub fn into_owned(self) -> File<'static> {
        File { data: self.data.into_owned().into() }
    }

    /// The title, which may be empty.
    pub fn title(&self) -> &[u8] {
        until_nought(self.data.get(TITLE).unwrap_or_default())
    }

    /// How wide and high the paper is, and the margins: left, top, right, bottom; in twips.
    pub fn paper(&self) -> [i32; 6] {
        std::array::from_fn(|at| long(&self.data, PAPER + 4 * at))
    }

    /// How many pages the document had when it was saved.
    pub fn pages(&self) -> u16 {
        word(&self.data, PAGES)
    }

    /// The fonts.
    pub fn fonts(&self) -> impl Iterator<Item = Font<'_>> {
        let list = self.data.get(long(&self.data, FONTS) as usize..).unwrap_or_default();
        let count = word(list, 0).into();
        list.get(2..)
            .unwrap_or_default()
            .as_chunks::<FONT>()
            .0
            .iter()
            .take(count)
            .map(|font| Font::parse(font))
    }

    /// The records, in the order of the file.
    pub fn records(&self) -> impl Iterator<Item = Record<'_>> {
        let mut rest = Some(RECORDS);
        std::iter::from_fn(move || {
            let from = rest.take()?;
            let is_end = long(&self.data, FONTS) as usize == from + 2;
            let Some((record, len)) = self.record(from) else {
                return (!is_end).then_some(Record::Broken(from));
            };
            rest = Some(from + len);
            Some(record)
        })
    }

    /// A record, and how long it is.
    fn record(&self, from: usize) -> Option<(Record<'_>, usize)> {
        let data = self.data.get(from..)?;
        Some(match word(data, 0) as i16 {
            BODY => self.paragraph(from).map(|(paragraph, len)| (Record::Body(paragraph), len))?,
            HEADER => self.paragraph(from).map(|(paragraph, len)| (Record::Header(paragraph), len))?,
            FOOTER => self.paragraph(from).map(|(paragraph, len)| (Record::Footer(paragraph), len))?,
            OBJECT => self.object(from).map(|(object, len)| (Record::Object(object), len))?,
            TABLE => self.table(from).map(|(table, len)| (Record::Table(table), len))?,
            _ => return None,
        })
    }

    fn paragraph(&self, from: usize) -> Option<(Paragraph<'_>, usize)> {
        let data = self.data.get(from..)?;
        let end = PARAGRAPH + usize::from(word(data, 16));
        let text = data.get(PARAGRAPH..end)?;
        let has_stops = word(data, 10) != 0;
        let stops = if has_stops { Some(data.get(end..end + STOPS)?) } else { None };
        // Bytes 2 and 4 are -1 for a paragraph with the usual margins, and a right margin alone.
        let paragraph = Paragraph {
            place: from + PARAGRAPH,
            right: Some(word(data, 4) as i16).filter(|&right| right != -1),
            left: if word(data, 2) as i16 == -1 {
                [0; 2]
            } else {
                [word(data, 6) as i16, word(data, 8) as i16]
            },
            alignment: word(data, 12),
            spacing: word(data, 14),
            text,
            stops: stops.map(|stops| {
                let count = usize::from(word(stops, 2)).min((STOPS - 4) / 4);
                &stops[4..4 + 4 * count]
            }),
        };
        Some((paragraph, end + if has_stops { STOPS } else { 0 }))
    }

    fn object(&self, from: usize) -> Option<(Object<'_>, usize)> {
        let data = self.data.get(from..)?;
        let outline = data.get(..OUTLINE)?;
        let mut object = Object {
            place: from,
            kind: word(outline, 10),
            is_in_text: word(outline, 4) == 3,
            page: word(outline, 6),
            edges: std::array::from_fn(|at| long(outline, 36 + 4 * at)),
            ..Object::default()
        };
        let mut len = OUTLINE;
        if let BITMAP | METAFILE | TEXT = object.kind {
            if object.kind == TEXT {
                object.font = Some(Font::parse(data.get(len..len + FONT)?));
                len += FONT;
            }
            let size = long(data.get(len..len + 4)?, 0) as usize;
            object.data = data.get(len + 4..)?.get(..size)?;
            len += 4 + size;
        }
        Some((object, len))
    }

    /// A table begins with how long it is, and has the outline of an object without two bytes. Then come the columns, each with where
    /// it begins and how wide it is, the rows, which have a number more, and for each row the heads of its cells and then their texts.
    fn table(&self, from: usize) -> Option<(Table<'_>, usize)> {
        const COUNTS: usize = 310;
        const COLUMNS: usize = 334;
        let len = usize::try_from(long(self.data.get(from..)?, 2)).ok()?.checked_add(6)?;
        let data = self.data.get(from..)?.get(..len)?;
        let [rows, columns] = [0, 4].map(|at| usize::try_from(long(data, COUNTS + at)).unwrap_or(usize::MAX));
        let widths = data.get(COLUMNS..)?.get(..columns.checked_mul(8)?)?;
        let heights = data.get(COLUMNS + widths.len()..)?.get(..rows.checked_mul(12)?)?;
        let mut at = COLUMNS + widths.len() + heights.len();
        let mut cells = Vec::new();
        for _ in 0..if columns > 0 { rows } else { 0 } {
            let heads = data.get(at..)?.get(..columns.checked_mul(CELL)?)?;
            at += heads.len();
            for head in heads.as_chunks::<CELL>().0 {
                let text = data.get(at..)?.get(..usize::try_from(long(head, 44)).ok()?)?;
                cells.push(Cell { font: word(head, 0), place: from + at, text });
                at += text.len();
            }
        }
        let table = Table {
            place: from,
            page: word(data, 244),
            edges: std::array::from_fn(|at| long(data, 34 + 4 * at)),
            columns: widths.as_chunks::<8>().0.iter().map(|column| long(column, 4)).collect(),
            rows: heights.as_chunks::<12>().0.iter().map(|row| long(row, 4)).collect(),
            cells,
        };
        Some((table, len))
    }
}

impl Font<'_> {
    fn parse(data: &[u8]) -> Font<'_> {
        Font {
            number: word(data, 0),
            name: until_nought(data.get(3..40).unwrap_or_default()),
            size: word(data, 40),
            look: word(data, 42),
        }
    }
}

fn until_nought(data: &[u8]) -> &[u8] {
    data.split(|&byte| byte == 0).next().unwrap_or_default()
}

/// Two bytes, the low one first, or 0 if they are not there.
pub(crate) fn word(data: &[u8], at: usize) -> u16 {
    data.get(at..).and_then(|rest| rest.first_chunk()).map_or(0, |bytes| u16::from_le_bytes(*bytes))
}

/// The same with four bytes.
fn long(data: &[u8], at: usize) -> i32 {
    data.get(at..).and_then(|rest| rest.first_chunk()).map_or(0, |bytes| i32::from_le_bytes(*bytes))
}
