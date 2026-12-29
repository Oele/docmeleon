//! Layouts: where on paper something stands. Pages, headers and footers, frames, tables and their rows and cells each have one.
//!
//! A layout says what it is on, what is in it, and which other layout says what it does not. Its measures stand in pieces with a
//! meaning each, in the older kind of file behind four letters in the layout itself, in the newer one in objects of their own.

use std::collections::BTreeMap;

use docmeleon_core::{Budget, Error, Length};
use docmeleon_text::{Border, Sides};

use crate::objects::{Id, Node, Objects, Reading, tag};
use crate::props::{length, lines};

/// The pieces that are read, by their letters.
const PIECES: [&[u8; 4]; 7] = [b"LGeo", b"LMar", b"LCol", b"LBor", b"LBck", b"LRel", b"LScl"];
/// Those that are not.
const OTHERS: [&[u8; 4]; 7] = [b"LHie", b"LGut", b"LJoi", b"LSdw", b"LLdr", b"LNum", b"SEnd"];
const SIZE: usize = 0;
const MARGINS: usize = 1;
const COLUMNS: usize = 2;
const BORDERS: usize = 3;
const FILL: usize = 4;
const RELATION: usize = 5;
const SCALE: usize = 6;

/// More columns than the program makes on a page.
const MOST_COLUMNS: u16 = 60;

/// A layout.
#[derive(Clone, Debug)]
pub(crate) struct Layout<'a> {
    pub(crate) tag: u16,
    pub(crate) node: Node<'a>,
    /// Which of its measures somebody has set, one bit for each.
    flags: u32,
    pub(crate) content: Option<Id>,
    pub(crate) base: Option<Id>,
    /// On which pages it is, and from which page on or on which one.
    pub(crate) pages: u16,
    pub(crate) from: u16,
    pieces: [Option<Reading<'a>>; 7],
    /// Of a table: the first of its columns.
    pub(crate) first_column: Option<Id>,
    /// Of a cell: its row and its column, and how many of each it goes over.
    pub(crate) place: [u16; 2],
    pub(crate) span: [u16; 2],
}

/// All layouts of a file.
pub(crate) struct Layouts<'a>(BTreeMap<Id, Layout<'a>>);

/// The number of a row or a column, and how high or wide it is if that is said.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Line {
    pub(crate) node: (Option<Id>, Option<Id>),
    pub(crate) number: u16,
    pub(crate) size: Option<Length>,
    /// Of a row that repeats another one: that.
    pub(crate) repeats: Option<Id>,
}

/// How a picture stands in its frame.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Scale {
    pub(crate) kind: u16,
    pub(crate) size: [Length; 2],
    pub(crate) start: [Length; 2],
}

/// What all layouts begin with: what they are in, bits, and what kind they are.
struct Head<'a> {
    node: Node<'a>,
    flags: u32,
}

fn head<'a>(numbers: &mut Reading<'a>, is_column: bool) -> Option<Head<'a>> {
    let node = numbers.node()?;
    if numbers.is_early() {
        numbers.u16()?;
        numbers.id()?;
    } else if !numbers.is_new() {
        numbers.ends()?;
    } else if numbers.u8()? != 0 {
        numbers.id()?;
    }
    numbers.skip(2 + 8)?;
    let flags = numbers.u32()?;
    numbers.skip(4 + 2 + 2)?;
    numbers.id()?;
    numbers.id()?;
    numbers.u16()?;
    if !is_column {
        numbers.words()?;
        numbers.u16()?;
    }
    Some(Head { node, flags })
}

/// A row or a column.
pub(crate) fn line(objects: &Objects<'_>, id: Option<Id>) -> Option<Line> {
    let (tag, mut numbers) = objects.any(id)?;
    if !matches!(tag, tag::ROW | tag::COLUMN | tag::HEADING_ROW) {
        return None;
    }
    let Head { node, .. } = head(&mut numbers, tag == tag::COLUMN)?;
    let (number, size) = (numbers.u16()?, numbers.i32()?);
    let mut repeats = None;
    if tag == tag::HEADING_ROW {
        numbers.u32()?;
        repeats = numbers.id()?;
    }
    let size = (size > 0).then(|| length(size));
    Some(Line { node: (node.next, node.inner), number, size, repeats })
}

fn is_layout(tag: u16) -> bool {
    matches!(
        tag,
        tag::PAGE
            | tag::HEADER
            | tag::FOOTER
            | tag::FRAME
            | tag::CELL
            | tag::JOINED_CELL
            | tag::TABLE_FRAME
            | tag::TABLE_LAYOUT
            | tag::HEADING_LAYOUT
            | tag::GROUP
    )
}

impl<'a> Layouts<'a> {
    pub(crate) fn read(objects: &'a Objects<'_>, budget: &mut Budget) -> Result<Layouts<'a>, Error> {
        let mut all = BTreeMap::new();
        for (id, tag, numbers) in objects.every().filter(|(_, tag, _)| is_layout(*tag)) {
            budget.work(numbers.rest().len())?;
            budget.memory(size_of::<Layout<'_>>() + 64)?;
            if let Some(layout) = layout(objects, tag, numbers) {
                all.insert(id, layout);
            }
        }
        Ok(Layouts(all))
    }

    /// The layout with this number.
    pub(crate) fn get(&self, id: Option<Id>) -> Option<&Layout<'a>> {
        self.0.get(&id?)
    }

    /// What a layout says of something, or the first of those that it is based on that says it.
    pub(crate) fn inherited<T>(
        &self,
        layout: &Layout<'a>,
        of: impl FnMut(&Layout<'a>) -> Option<T>,
    ) -> Option<T> {
        /// No layout is based on more of them.
        const DEEPEST: usize = 10;
        let below = std::iter::successors(Some(layout), |layout| self.get(layout.base));
        below.take(DEEPEST).find_map(of)
    }
}

fn layout<'a>(objects: &'a Objects<'_>, tag: u16, mut numbers: Reading<'a>) -> Option<Layout<'a>> {
    let Head { node, flags } = head(&mut numbers, false)?;
    let mut layout = Layout {
        tag,
        node,
        flags,
        content: None,
        base: None,
        pages: 0,
        from: 0,
        pieces: [None; 7],
        first_column: None,
        place: [0; 2],
        span: [1; 2],
    };
    if numbers.is_new() {
        layout.newer(objects, &mut numbers)?
    } else {
        layout.older(&mut numbers)?
    }
    Some(layout)
}

impl<'a> Layout<'a> {
    fn is_cell(&self) -> bool {
        matches!(self.tag, tag::CELL | tag::JOINED_CELL)
    }

    fn newer(&mut self, objects: &'a Objects<'_>, numbers: &mut Reading<'a>) -> Option<()> {
        const NAMES_STYLE: u8 = 1;
        const NAMES_TEXT_STYLE: u8 = 2;
        /// From this version on a layout names one style more.
        const TWO_NAMES: u16 = 0x0900;
        self.content = numbers.id()?;
        self.base = numbers.id()?;
        numbers.id()?;
        let names = numbers.u8()?;
        if names & NAMES_STYLE != 0 {
            numbers.skip(4)?;
            numbers.words()?;
            if numbers.version >= TWO_NAMES {
                numbers.words()?;
            }
            numbers.u16()?;
        }
        if names & NAMES_TEXT_STYLE != 0 {
            numbers.skip(6)?;
            numbers.words()?;
            numbers.u16()?;
        }
        let mut piece = |numbers: &mut Reading<'a>, at: Option<usize>| {
            let piece = objects.any(numbers.id()?).and_then(|(_, mut piece)| {
                piece.id()?;
                piece.id()?;
                Some(piece)
            });
            if let Some(at) = at {
                self.pieces[at] = piece;
            }
            Some(())
        };
        for at in [Some(SIZE), Some(SCALE), Some(MARGINS), Some(BORDERS), Some(FILL)] {
            piece(numbers, at)?;
        }
        numbers.additions()?;
        if matches!(self.tag, tag::CELL | tag::JOINED_CELL) {
            self.place = [numbers.u16()?, numbers.u8()?.into()];
            numbers.skip(5)?;
            numbers.id()?;
            numbers.id()?;
            numbers.u16()?;
            if self.tag == tag::JOINED_CELL {
                self.span = [numbers.u16()?, numbers.u16()?];
            }
            return Some(());
        }
        if numbers.u8()? == 0 {
            numbers.u8()?;
            (self.pages, self.from) = (numbers.u16()?, numbers.u16()?);
            numbers.skip(2)?;
        }
        if numbers.u8()? != 0 {
            // The paragraph that it hangs on.
            numbers.id()?;
        }
        for at in [Some(COLUMNS), None, None, None] {
            piece(numbers, at)?;
        }
        numbers.additions()?;
        if self.tag == tag::TABLE_LAYOUT {
            self.first_column = numbers.id()?;
        }
        if matches!(self.tag, tag::PAGE | tag::TABLE_LAYOUT | tag::HEADING_LAYOUT) {
            return Some(());
        }
        if numbers.u8()? == 0 {
            numbers.skip(3 + 4)?;
            numbers.words()?;
        } else {
            numbers.u8()?;
        }
        piece(numbers, Some(RELATION))
    }

    fn older(&mut self, numbers: &mut Reading<'a>) -> Option<()> {
        if numbers.is_early() {
            numbers.id()?;
        } else {
            let is_short = numbers.u16()? != 0;
            numbers.ends()?;
            if is_short {
                numbers.u16()?;
                self.content = numbers.id()?;
                return self.pieces(numbers);
            }
        }
        (self.pages, self.from) = (numbers.u16()?, numbers.u16()?);
        numbers.skip(12 + 4)?;
        self.content = numbers.id()?;
        let has_tabs = numbers.u16()? != 0;
        numbers.skip(6)?;
        if has_tabs {
            numbers.u16()?;
            numbers.id()?;
            numbers.skip(6)?;
        }
        numbers.words()?;
        numbers.words()?;
        numbers.id()?;
        numbers.words()?;
        self.pieces(numbers)
    }

    /// The pieces in a layout of the older kind. Each ends where the next one begins.
    fn pieces(&mut self, numbers: &mut Reading<'a>) -> Option<()> {
        loop {
            let letters = numbers.take(4)?;
            if letters == b"SEnd" {
                break;
            }
            let rest = numbers.rest();
            // Measures of the size could look like letters.
            let least = match letters {
                b"LGeo" => 28,
                b"LMar" => 16,
                _ => 0,
            };
            let is_next = |letters: &[u8]| PIECES.iter().chain(&OTHERS).any(|&known| letters == known);
            let len = (least..rest.len()).find(|&at| rest.get(at..at + 4).is_some_and(is_next))?;
            let own = numbers.take(len)?;
            let mut piece = numbers.of(own);
            if letters == b"LHie" {
                self.base = if piece.is_early() {
                    piece.id()
                } else {
                    piece.u16().filter(|&has_base| has_base != 0).and_then(|_| piece.id())
                }
                .flatten();
            } else if let Some(at) = PIECES.iter().position(|&known| letters == known) {
                self.pieces[at] = Some(piece);
            }
        }
        if self.tag == tag::TABLE_LAYOUT {
            numbers.additions()?;
            self.first_column = numbers.id()?;
        }
        if self.is_cell() {
            numbers.additions()?;
            self.place = [numbers.u16()?, numbers.u8()?.into()];
            numbers.skip(3)?;
            if self.tag == tag::JOINED_CELL {
                self.span = [numbers.u16()?, numbers.u16()?];
            }
        }
        Some(())
    }

    /// Whether somebody gave it its height. Without that a frame grows with what is in it, and a page is as high as the paper of
    /// the printer, whatever height stands here.
    pub(crate) fn has_own_height(&self) -> bool {
        self.flags & 2 != 0
    }

    /// Its width and its height.
    pub(crate) fn size(&self) -> Option<[Length; 2]> {
        let mut numbers = self.pieces[SIZE]?;
        let size = [length(numbers.i32()?), length(numbers.i32()?)];
        Some(size).filter(|[width, _]| *width > Length::ZERO)
    }

    /// How far it is from the top of what it is on.
    pub(crate) fn top(&self) -> Option<Length> {
        let mut numbers = self.pieces[SIZE]?;
        numbers.skip(12)?;
        numbers.i32().map(length)
    }

    /// Of a picture: how its size in the frame is found, that size, and where in the frame it begins.
    pub(crate) fn scale(&self) -> Option<Scale> {
        let mut numbers = self.pieces[SCALE]?;
        let kind = numbers.u16()?;
        numbers.u32()?;
        let size = [length(numbers.i32()?), length(numbers.i32()?)];
        numbers.skip(3)?;
        Some(Scale { kind, size, start: [length(numbers.i32()?), length(numbers.i32()?)] })
    }

    /// Left, top, right and bottom.
    pub(crate) fn margins(&self) -> Option<[Length; 4]> {
        let mut numbers = self.pieces[MARGINS]?;
        let mut margins = [Length::ZERO; 4];
        for margin in &mut margins {
            *margin = length(numbers.i32()?);
        }
        Some(margins)
    }

    /// The columns: how wide each is, and the room after it.
    pub(crate) fn columns(&self) -> Option<Vec<[Length; 2]>> {
        let mut numbers = self.pieces[COLUMNS]?;
        let count = numbers.u16()?.min(MOST_COLUMNS);
        (0..count).map(|_| Some([length(numbers.i32()?), length(numbers.i32()?)])).collect()
    }

    pub(crate) fn borders(&self) -> Option<Sides<Option<Border>>> {
        lines(&mut self.pieces[BORDERS]?)
    }

    pub(crate) fn fill(&self) -> Option<Reading<'a>> {
        self.pieces[FILL]
    }

    /// How it stands to what it hangs on: the kind, at which corner or edge, and how far it is from there to the right.
    pub(crate) fn relation(&self) -> Option<(u8, u8, Length)> {
        let mut numbers = self.pieces[RELATION]?;
        Some((numbers.u8()?, numbers.u8()?, length(numbers.i32()?)))
    }
}
