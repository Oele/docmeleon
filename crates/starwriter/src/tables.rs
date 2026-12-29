//! Tables. A box has a text, or lines of boxes again.

use std::collections::HashMap;

use docmeleon_core::{Color, Error, How, Length, Unit, What};
use docmeleon_text::{
    Alignment, Block, Cell, CellJoin, Paragraph, Row, RowHeight, Sides, Table, VerticalAlign,
};

use crate::attributes::{self, id};
use crate::bytes::{Record, Records};
use crate::file::Version;
use crate::frames::{Format, format_of};
use crate::read::{Flow, Reader};

/// What stands for a width that is that of the text.
const FULL: i64 = 0xffff;

/// The formats that lines and boxes of a table have in common, by their numbers.
#[derive(Default)]
struct Shared<'a> {
    formats: HashMap<u16, Format<'a>>,
    next: u16,
}

impl<'a> Shared<'a> {
    /// The format of a line or a box, and what is in it.
    fn format(&mut self, record: &Record<'a>, version: Version) -> Option<(Format<'a>, &'a [u8])> {
        /// It has the format with a number.
        const OF_ANOTHER: u8 = 0x20;
        /// Others may have its format.
        const FOR_OTHERS: u8 = 0x40;
        let mut split = record.split()?;
        let mut rest = Records::new(split.rest.0);
        let before = rest;
        let own = rest.next().filter(|own| own.kind == b'f').map(|own| format_of(&own));
        let inside = if own.is_some() { rest.rest } else { before.rest };
        if version == Version::Five {
            if split.flags & OF_ANOTHER != 0 {
                let number = split.fixed.word()?;
                return Some((self.formats.get(&number).cloned().unwrap_or_default(), inside));
            }
            let own = own.unwrap_or_default();
            if split.flags & FOR_OTHERS != 0 {
                self.formats.insert(self.next, own.clone());
                self.next = self.next.wrapping_add(1);
            }
            return Some((own, inside));
        }
        let number = split.fixed.word()?;
        if let Some(own) = own {
            self.formats.insert(number, own.clone());
            return Some((own, inside));
        }
        Some((self.formats.get(&number).cloned().unwrap_or_default(), inside))
    }
}

/// A line of a table, and its boxes.
struct Line<'a> {
    format: Format<'a>,
    boxes: Vec<Boxed<'a>>,
}

/// A box: it has lines of its own, or else a text.
struct Boxed<'a> {
    format: Format<'a>,
    lines: Vec<Line<'a>>,
    text: &'a [u8],
}

impl Boxed<'_> {
    /// How wide it is, as a part of its line.
    fn part(&self) -> i64 {
        self.format.size().map_or(0, |size| size.width)
    }
}

/// A row while a table is made: how high it is, and its cells.
type Made = (RowHeight, Vec<Cell>);

impl<'a> Reader<'a> {
    /// A table, and what its format says.
    pub(crate) fn table(
        &mut self,
        record: &Record<'a>,
        flow: &Flow,
    ) -> Result<(Option<Table>, Format<'a>), Error> {
        let Some(split) = record.split() else { return Ok((None, Format::default())) };
        let mut records = Records::new(split.rest.0);
        let first = records.clone().next().filter(|own| own.kind == b'f');
        let format = first.map(|own| format_of(&own)).unwrap_or_default();
        let beside = format.beside();
        let room = (flow.width - beside.left - beside.right).max(0);
        let across = format.get(id::ACROSS).and_then(attributes::place).map_or(0, |place| place.1);
        let own = format.size().map(|size| size.width).filter(|&width| width > 0 && width < FULL);
        let width = Length::twips(own.unwrap_or(room));
        let (alignment, left) = match across {
            1 => (Alignment::Right, 0),
            2 => (Alignment::Center, 0),
            _ => (Alignment::Left, beside.left),
        };
        let lines = self.lines(&mut records, &mut Shared::default())?;
        if records.is_broken() {
            self.damage();
        }
        let mut padding = None;
        let made = self.rows(&lines, width, &mut padding)?;
        let padding = padding.unwrap_or_default();
        let row = |(height, cells)| Row {
            cells,
            alignment,
            left: Length::twips(left),
            height,
            padding,
            heading: false,
            keep_together: false,
        };
        let rows: Vec<Row> = made.into_iter().map(row).filter(|row| !row.cells.is_empty()).collect();
        Ok(((!rows.is_empty()).then_some(Table { rows }), format))
    }

    /// The lines of a table or a box, in the order in which their formats are numbered.
    fn lines(&mut self, records: &mut Records<'a>, shared: &mut Shared<'a>) -> Result<Vec<Line<'a>>, Error> {
        self.budget.depth(self.depth)?;
        self.depth += 1;
        let mut lines = Vec::new();
        for record in records.by_ref().filter(|record| record.kind == b'L') {
            let Some((format, inside)) = shared.format(&record, self.version) else {
                self.damage();
                continue;
            };
            self.budget.memory(size_of::<Line<'_>>() + format.size_in_memory())?;
            let mut boxes = Vec::new();
            for record in Records::new(inside).filter(|own| own.kind == b't') {
                let Some((format, inside)) = shared.format(&record, self.version) else {
                    self.damage();
                    continue;
                };
                self.budget.memory(size_of::<Boxed<'_>>() + format.size_in_memory())?;
                let mut own = Records::new(inside);
                let has_lines = own.clone().next().is_some_and(|own| own.kind == b'L');
                let lines = if has_lines { self.lines(&mut own, shared)? } else { Vec::new() };
                boxes.push(Boxed { format, lines, text: inside });
            }
            lines.push(Line { format, boxes });
        }
        self.depth -= 1;
        Ok(lines)
    }

    /// Lines as rows.
    fn rows(
        &mut self,
        lines: &[Line<'a>],
        width: Length,
        padding: &mut Option<Sides<Length>>,
    ) -> Result<Vec<Made>, Error> {
        let mut rows = Vec::new();
        for Line { format, boxes } in lines {
            let height = match format.size() {
                Some(size) if size.height > 0 && size.is_exact => {
                    RowHeight::Exactly(Length::twips(size.height))
                }
                Some(size) if size.height > 0 => RowHeight::AtLeast(Length::twips(size.height)),
                _ => RowHeight::Auto,
            };
            let all = boxes.iter().map(Boxed::part).sum::<i64>();
            let mut made = Vec::new();
            for own in boxes {
                let width = if all > 0 { width.scaled(own.part(), all) } else { width };
                made.push(if own.lines.is_empty() {
                    let cell = self.cell(&own.format, own.text, width, padding)?;
                    vec![(RowHeight::Auto, vec![cell])]
                } else {
                    self.rows(&own.lines, width, padding)?
                });
            }
            rows.extend(self.beside_each_other(height, made)?);
        }
        Ok(rows)
    }

    /// A box with a text.
    fn cell(
        &mut self,
        format: &Format<'a>,
        text: &'a [u8],
        width: Length,
        padding: &mut Option<Sides<Length>>,
    ) -> Result<Cell, Error> {
        const FORMULA: u16 = 0x6003;
        self.budget.memory(size_of::<Cell>())?;
        let mut cell = Cell { width, ..Cell::default() };
        let mut room = Sides::default();
        if let Some((sides, own)) = format.get(id::BORDERS).and_then(attributes::borders) {
            (cell.borders, room) = (sides, own);
            padding.get_or_insert(own);
        }
        match format.get(id::BACKGROUND).map(attributes::background) {
            Some(Some(Some(behind))) => cell.fill = Color::Rgb(behind),
            Some(None) => self.lose(What::Table, How::Dropped),
            _ => {}
        }
        cell.align = match format.get(id::DOWN).and_then(attributes::place).map(|place| place.1) {
            Some(2) => VerticalAlign::Middle,
            Some(3) => VerticalAlign::Bottom,
            _ => VerticalAlign::Top,
        };
        if format.get(FORMULA).is_some() {
            self.lose(What::Field, How::Dropped);
        }
        let inner = (width - room.left - room.right).in_units(Unit::TWIP).max(0);
        cell.blocks = self.story(text, &Flow { is_main: false, width: inner, frame: None })?;
        if !matches!(cell.blocks.last(), Some(Block::Paragraph(_))) {
            cell.blocks.push(Block::Paragraph(Paragraph::default()));
        }
        Ok(cell)
    }

    /// Boxes beside each other, each with its rows, as rows that go through all of them.
    fn beside_each_other(&mut self, height: RowHeight, boxes: Vec<Vec<Made>>) -> Result<Vec<Made>, Error> {
        let count = boxes.iter().map(Vec::len).max().unwrap_or(0);
        if count <= 1 {
            let cells = boxes.into_iter().flatten().flat_map(|(_, cells)| cells).collect();
            return Ok(vec![(height, cells)]);
        }
        if boxes.iter().any(|own| own.len() > 1 && own.len() < count) {
            // Lines beside each other that do not end at the same height.
            self.lose(What::Table, How::Approximated);
        }
        let mut rows: Vec<Made> = vec![(RowHeight::Auto, Vec::new()); count];
        for mut own in boxes {
            let below = count - own.len();
            if let Some((_, last)) = own.last_mut() {
                let mut under = last.clone();
                self.budget.memory((below + 1).saturating_mul(under.len() * size_of::<Cell>()))?;
                for cell in &mut under {
                    cell.join = CellJoin::WithAbove;
                    cell.blocks = vec![Block::Paragraph(Paragraph::default())];
                }
                if below > 0 {
                    for cell in last.iter_mut().filter(|cell| cell.join == CellJoin::None) {
                        cell.join = CellJoin::First;
                    }
                    own.extend(std::iter::repeat_n((RowHeight::Auto, under), below));
                }
            }
            for (row, (height, cells)) in rows.iter_mut().zip(own) {
                if row.0 == RowHeight::Auto {
                    row.0 = height;
                }
                row.1.extend(cells);
            }
        }
        Ok(rows)
    }
}
