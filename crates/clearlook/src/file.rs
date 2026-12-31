//! The parts of a file, as they stand in it.

use std::borrow::Cow;

use docmeleon_core::{Budget, Error};

/// How a file starts: a mark, how long its head is, and a version that was 100 in all files.
const MARK: [u8; 6] = [0xce, 0xce, 0xf6, 0, 100, 0];
/// Where something stands behind the head that was 0 in nearly all files, and how long it is. The head says how many orders there are
/// in it by which a transform sorts, and whether they are of the newer kind, which are longer.
const BEHIND_HEAD: usize = 0xf8;
const BEHIND: usize = 126;
const ORDERS: usize = 0x3f;
const HAS_LONG_ORDERS: usize = 0x3e;
const ORDER: usize = 61;
const LONG_ORDER: usize = 96;
/// How long the name of a font or a style can be.
const NAME: usize = 32;
/// How long a style is.
const STYLE: usize = 96;
/// The head of a printer, and where in it is how long the rest is.
const PRINTER: usize = 100;
const PRINTER_REST: usize = 14;
/// How long the heads of areas and cells are, and what they start with.
const HEAD: usize = 128;
const AREA_START: [u8; 3] = [0x40, 0, 2];
const CELL: u16 = 0xbebe;

/// A document of Clearlook.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct File<'a> {
    data: Cow<'a, [u8]>,
}

/// What is in a file.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Contents<'a> {
    /// Its head: the paper, its margins, and more.
    pub head: &'a [u8],
    /// Its fonts, with their numbers.
    pub fonts: Vec<(u16, &'a [u8])>,
    /// Its styles, 92 bytes each.
    pub styles: Vec<&'a [u8]>,
    /// Its pictures, with their numbers and where they begin.
    pub pictures: Vec<(u32, usize, &'a [u8])>,
    /// Its areas. The first is that of the text.
    pub areas: Vec<Area<'a>>,
    /// Where it is broken, if it is. What is before that is there.
    pub broken: Option<usize>,
}

/// A part of the page with rows of cells in it, and perhaps more areas.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Area<'a> {
    /// Where it begins.
    pub place: usize,
    /// What it says of itself.
    pub head: &'a [u8],
    /// Its cells, from the top, and those beside each other from the left.
    pub rows: Vec<Vec<Cell<'a>>>,
    /// The areas in it.
    pub areas: Vec<Area<'a>>,
}

/// A part of an area with text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Cell<'a> {
    /// Where it begins.
    pub place: usize,
    /// What it says of itself.
    pub head: &'a [u8],
    /// Its tab stops.
    pub tabs: Vec<Stop>,
    /// Its text, one for each column that has any.
    pub texts: Vec<Text<'a>>,
}

/// A tab stop.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stop {
    /// Where it is, in twentieths of a point from the left edge of the text.
    pub at: u32,
    /// The letter with which the room before it is filled, the one that stands at it, and two bytes with bits.
    pub what: [u8; 4],
}

/// The text of a cell.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Text<'a> {
    /// Where it begins.
    pub place: usize,
    /// Its letters.
    pub letters: &'a [u8],
    /// What is said of them, in groups of 8 bytes.
    pub marks: &'a [[u8; 8]],
}

/// Something that is said of the text from some letter on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Mark {
    /// Before which letter it stands.
    pub at: usize,
    /// What it is.
    pub kind: u8,
    /// How much, in three bytes.
    pub value: u32,
}

/// Whether these bytes are a document of Clearlook.
pub fn is_clearlook(data: &[u8]) -> bool {
    data.starts_with(&MARK) && data.len() > BEHIND_HEAD + BEHIND
}

impl<'a> File<'a> {
    /// Takes the bytes of a file.
    pub fn parse(data: &'a [u8]) -> Result<File<'a>, Error> {
        if is_clearlook(data) { Ok(File { data: data.into() }) } else { Err(Error::NotThisFormat) }
    }

    /// The bytes of the file.
    pub fn to_bytes(&self) -> &[u8] {
        &self.data
    }

    /// The same without the bytes that it was read from.
    pub fn into_owned(self) -> File<'static> {
        File { data: self.data.into_owned().into() }
    }

    /// What is in it, up to where it is broken.
    pub fn contents(&self, budget: &mut Budget) -> Result<Contents<'_>, Error> {
        let mut contents = Contents { head: &self.data[..BEHIND_HEAD], ..Contents::default() };
        let order = if self.data[HAS_LONG_ORDERS] == 0 { ORDER } else { LONG_ORDER };
        let at = BEHIND_HEAD + BEHIND + order * usize::from(self.data[ORDERS]);
        let mut bytes = Bytes { data: &self.data, at, has_fonts_in_areas: false };
        let mut is_whole = bytes.contents(&mut contents, budget)?.is_some();
        if contents.fonts.is_empty() && contents.areas.is_empty() {
            // In the oldest files the fonts are in the areas, and what comes before these is not known.
            budget.work(self.data.len())?;
            let first = [&AREA_START[..], &[1], &[0xff; 8]].concat();
            if let Some(at) = self.data.windows(first.len()).position(|bytes| bytes == first) {
                bytes = Bytes { data: &self.data, at, has_fonts_in_areas: true };
                is_whole = bytes.areas(&mut contents, budget)?.is_some();
            }
        }
        if !is_whole {
            contents.broken = Some(bytes.at.min(self.data.len()));
        }
        Ok(contents)
    }
}

impl Contents<'_> {
    /// Number of rules for sorting merge data before filling in a template.
    pub fn sort_orders(&self) -> u8 {
        self.head.get(ORDERS).copied().unwrap_or(0)
    }
}

/// The bytes of a file, and how far they were read. What gives nothing is broken off, or cannot be right.
struct Bytes<'a> {
    data: &'a [u8],
    at: usize,
    has_fonts_in_areas: bool,
}

/// What a file gives where it may be broken, unless there is too much of it.
type Found<T> = Result<Option<T>, Error>;

/// Takes what is there, or gives nothing.
macro_rules! some {
    ($found:expr) => {
        match $found {
            Some(found) => found,
            None => return Ok(None),
        }
    };
}

impl<'a> Bytes<'a> {
    fn take(&mut self, len: usize) -> Option<&'a [u8]> {
        let bytes = self.data.get(self.at..self.at.checked_add(len)?)?;
        self.at += len;
        Some(bytes)
    }

    fn long(&mut self) -> Option<usize> {
        self.take(4).map(|bytes| long(bytes, 0) as usize)
    }

    /// How many of something there are that take at least so many bytes each.
    fn count(&mut self, least: usize) -> Option<usize> {
        let count = self.long()?;
        let is_likely = count <= (self.data.len() - self.at) / least;
        if !is_likely {
            self.at -= 4;
        }
        is_likely.then_some(count)
    }

    fn contents(&mut self, contents: &mut Contents<'a>, budget: &mut Budget) -> Found<()> {
        some!(self.fonts(contents, budget)?);
        let count = some!(self.count(STYLE));
        budget.memory(count * size_of::<&[u8]>())?;
        for _ in 0..count {
            // How long it is counts too.
            let len = some!(self.long().filter(|&len| len >= STYLE));
            contents.styles.push(some!(self.take(len - 4)));
        }
        let count = some!(self.count(8));
        budget.memory(count * size_of::<(u32, usize, &[u8])>())?;
        let numbers = some!(self.take(4 * count));
        for number in numbers.as_chunks::<4>().0 {
            let len = some!(self.long());
            contents.pictures.push((long(number, 0), self.at, some!(self.take(len))));
        }
        for _ in 0..word(contents.head, 6) {
            // There can be fewer than the head says.
            if self.data[self.at..].starts_with(&AREA_START) {
                break;
            }
            let head = some!(self.take(PRINTER));
            some!(self.take(long(head, PRINTER_REST) as usize));
        }
        self.areas(contents, budget)
    }

    fn fonts(&mut self, contents: &mut Contents<'a>, budget: &mut Budget) -> Found<()> {
        let count = some!(self.count(2 + NAME));
        budget.memory(count * size_of::<(u16, &[u8])>())?;
        for _ in 0..count {
            let font = some!(self.take(2 + NAME));
            contents.fonts.push((word(font, 0), &font[2..]));
        }
        Ok(Some(()))
    }

    fn areas(&mut self, contents: &mut Contents<'a>, budget: &mut Budget) -> Found<()> {
        while self.at < self.data.len() {
            let (area, is_whole) = self.area(contents, 0, budget)?;
            contents.areas.extend(area);
            if !is_whole {
                return Ok(None);
            }
        }
        Ok(Some(()))
    }

    /// An area, and whether all of it is there.
    fn area(
        &mut self,
        contents: &mut Contents<'a>,
        depth: usize,
        budget: &mut Budget,
    ) -> Result<(Option<Area<'a>>, bool), Error> {
        budget.depth(depth)?;
        budget.memory(size_of::<Area<'_>>())?;
        let place = self.at;
        let Some(head) = self.take(HEAD).filter(|head| head.starts_with(&AREA_START)) else {
            self.at = place;
            return Ok((None, false));
        };
        let mut area = Area { place, head, rows: Vec::new(), areas: Vec::new() };
        if self.has_fonts_in_areas && self.fonts(contents, budget)?.is_none() {
            return Ok((Some(area), false));
        }
        let is_whole = self.inside(&mut area, contents, depth, budget)?.is_some();
        Ok((Some(area), is_whole))
    }

    fn inside(
        &mut self,
        area: &mut Area<'a>,
        contents: &mut Contents<'a>,
        depth: usize,
        budget: &mut Budget,
    ) -> Found<()> {
        for _ in 0..some!(self.count(4)) {
            let count = some!(self.count(HEAD));
            budget.memory(size_of::<Vec<Cell<'_>>>() + count * size_of::<Cell<'_>>())?;
            area.rows.push(Vec::new());
            for _ in 0..count {
                let cell = some!(self.cell(budget)?);
                area.rows.last_mut().expect("just made").push(cell);
            }
        }
        for _ in 0..some!(self.count(HEAD)) {
            let (inner, is_whole) = self.area(contents, depth + 1, budget)?;
            area.areas.extend(inner);
            if !is_whole {
                return Ok(None);
            }
        }
        Ok(Some(()))
    }

    fn cell(&mut self, budget: &mut Budget) -> Found<Cell<'a>> {
        let place = self.at;
        let is_cell = |head: &&[u8]| word(head, 0) == CELL && long(head, 2) as usize == HEAD;
        let head = some!(self.take(HEAD).filter(is_cell));
        let mut cell = Cell { place, head, tabs: Vec::new(), texts: Vec::new() };
        if head[0x12] != 0 {
            let count = some!(self.count(8));
            budget.memory(count * size_of::<Stop>())?;
            let stops = some!(self.take(8 * count)).as_chunks::<8>().0;
            let stop =
                |&[a, b, c, d, what @ ..]: &[u8; 8]| Stop { at: u32::from_le_bytes([a, b, c, d]), what };
            cell.tabs = stops.iter().map(stop).collect();
        }
        let count = some!(self.count(8));
        budget.memory(count * size_of::<Text<'_>>())?;
        for _ in 0..count {
            let len = some!(self.long());
            let place = self.at;
            let letters = some!(self.take(len));
            let count = some!(self.count(8));
            let marks = some!(self.take(8 * count)).as_chunks().0;
            budget.work(len + count)?;
            cell.texts.push(Text { place, letters, marks });
        }
        Ok(Some(cell))
    }
}

impl Text<'_> {
    /// What is said of the letters, in the order of the file. Some stand before the first letter.
    pub fn marks(&self) -> impl Iterator<Item = Mark> {
        self.marks.iter().map(|mark| Mark {
            at: usize::try_from(long(mark, 0).cast_signed()).unwrap_or(0),
            kind: mark[7],
            value: long(mark, 4) & 0xff_ffff,
        })
    }
}

/// A number of two bytes.
pub(crate) fn word(data: &[u8], at: usize) -> u16 {
    data.get(at..).and_then(|rest| rest.first_chunk()).map_or(0, |bytes| u16::from_le_bytes(*bytes))
}

/// A number of four bytes.
pub(crate) fn long(data: &[u8], at: usize) -> u32 {
    data.get(at..).and_then(|rest| rest.first_chunk()).map_or(0, |bytes| u32::from_le_bytes(*bytes))
}

/// What is before the first nought.
pub(crate) fn name(bytes: &[u8]) -> &[u8] {
    let len = bytes.iter().position(|&byte| byte == 0).unwrap_or(bytes.len());
    &bytes[..len]
}
