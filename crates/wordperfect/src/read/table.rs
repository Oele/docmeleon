//! Tables, and columns next to each other.

use std::rc::Rc;

use docmeleon_core::{Color, Length, Rgb};
use docmeleon_text::*;

use super::state::length;
use super::story::{Columns, Edges};

/// A table can have so many columns.
const MOST_COLUMNS: usize = 32;

fn word(data: &[u8], at: usize) -> Option<u16> {
    data.get(at..at + 2).map(|b| u16::from_le_bytes([b[0], b[1]]))
}

/// What a code says of the table that starts after it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Definition {
    /// Where it stands: 0 left, 1 right, 2 in the middle, 3 from margin to margin, 4 at a place of its own.
    place: u8,
    /// How grey a cell with a shade is, in percents.
    shade: u8,
    /// Its left edge.
    left: i32,
    /// The room in each cell.
    padding: Sides<i32>,
    /// How many rows are shown again on each page.
    headings: usize,
    /// Of each column its width, the attributes of its text and where that stands.
    columns: Vec<(i32, u16, u8)>,
}

impl Definition {
    pub(super) fn of_code(data: &[u8]) -> Option<Definition> {
        // First comes what held before, with as many columns as the table before this one had.
        let old = usize::from(word(data, 2)?);
        let new = data.get(24 + 5 * old..)?;
        let count = usize::from(word(new, 2)?).min(MOST_COLUMNS);
        let number = |at: usize| word(new, at).map(i32::from);
        let mut columns = Vec::new();
        for i in 0..count {
            let kind = *new.get(24 + 4 * count + i)?;
            columns.push((number(24 + 2 * i)?, word(new, 24 + 2 * (count + i))?, kind & 7));
        }
        Some(Definition {
            place: new[0] & 7,
            shade: new[1].min(100),
            left: number(6)?,
            padding: Sides { left: number(8)?, right: number(10)?, top: number(12)?, bottom: number(14)? },
            headings: number(16)?.try_into().unwrap_or(0),
            columns,
        })
    }

    fn width(&self, from: usize, count: usize) -> i32 {
        self.columns.iter().skip(from).take(count).map(|column| column.0).sum()
    }
}

/// A row that is not done yet.
#[derive(Default)]
struct NewRow {
    height: RowHeight,
    /// Of each column the lines around it, as the file has them.
    borders: Vec<u16>,
    cells: Vec<Cell>,
}

/// A table that is not done yet.
pub(super) struct TableFrame {
    definition: Rc<Definition>,
    /// The left edge of the text around it.
    edge: i32,
    rows: Vec<Row>,
    row: NewRow,
    /// The cell that the text is in now, and the first of its columns.
    cell: Option<(usize, Cell)>,
}

/// Something that text is in, with the text that came before it.
pub(super) enum Frame {
    Table { table: Box<TableFrame>, before: Vec<Block>, alignment: Alignment },
    Parallel { columns: Rc<Columns>, cells: Vec<Cell>, before: Vec<Block> },
}

impl TableFrame {
    pub(super) fn new(definition: Rc<Definition>, edge: i32) -> TableFrame {
        TableFrame { definition, edge, rows: Vec::new(), row: NewRow::default(), cell: None }
    }

    pub(super) fn has_cell(&self) -> bool {
        self.cell.is_some()
    }

    /// The edges of the text in the cell.
    pub(super) fn edges(&self) -> Edges {
        let table = &self.definition;
        let (from, count) = self.cell.as_ref().map_or((0, 1), |(from, _)| (*from, self.span(*from)));
        let left = table.left + table.width(0, from);
        let right = left + table.width(from, count) - table.padding.right;
        [left + table.padding.left, right.max(left + table.padding.left)]
    }

    /// How many columns the cell has that is open now. Its width tells.
    fn span(&self, from: usize) -> usize {
        let Some((_, cell)) = &self.cell else { return 1 };
        let count = self.definition.columns.len().saturating_sub(from).max(1);
        (1..=count).find(|&n| length(self.definition.width(from, n)) == cell.width).unwrap_or(1)
    }

    /// Ends the cell, with this text.
    pub(super) fn end_cell(&mut self, blocks: Vec<Block>) {
        if let Some((_, cell)) = self.cell.take() {
            self.row.cells.push(Cell { blocks, ..cell });
        }
    }

    /// Ends the row, if there is one.
    pub(super) fn end_row(&mut self) {
        let row = std::mem::take(&mut self.row);
        if row.cells.is_empty() {
            return;
        }
        let table = &self.definition;
        let alignment = match table.place {
            1 => Alignment::Right,
            2 => Alignment::Center,
            _ => Alignment::Left,
        };
        self.rows.push(Row {
            cells: row.cells,
            alignment,
            left: if alignment == Alignment::Left && table.left > 0 {
                length(table.left - self.edge)
            } else {
                Length::ZERO
            },
            height: row.height,
            padding: table.padding.map(length),
            heading: self.rows.len() < table.headings,
            keep_together: false,
        });
    }

    /// Starts a row, by the data of its code.
    pub(super) fn start_row(&mut self, data: &[u8]) {
        // What held before comes first here too: a byte, a height, and lines with their length.
        let old = usize::from(data.get(3).copied().unwrap_or(0) & 0x7f);
        let new = data.get(4 + old..).unwrap_or_default();
        let (Some(&flags), Some(height), Some(&len)) = (new.first(), word(new, 1), new.get(3)) else {
            return;
        };
        let lines = new.get(4..).unwrap_or_default();
        let lines = &lines[..usize::from(len & 0x7f).min(lines.len())];
        self.row.height = match flags & 2 {
            0 if height > 0 => RowHeight::Exactly(length(height.into())),
            _ => RowHeight::Auto,
        };
        let mut count = 1;
        let mut put = |is_count: bool, value: u16| {
            if is_count {
                count = usize::from(value).min(MOST_COLUMNS);
            } else {
                self.row.borders.extend(std::iter::repeat_n(value, count));
                self.row.borders.truncate(MOST_COLUMNS);
                count = 1;
            }
        };
        if len & 0x80 != 0 {
            for value in lines.as_chunks::<2>().0.iter().map(|&b| u16::from_le_bytes(b)) {
                put(value & 0x8000 != 0, value & 0x7fff);
            }
        } else {
            // Before WordPerfect 5.1 was ready it had less of them.
            for &value in lines {
                let value = u16::from(value);
                let is_count = value & 0x80 != 0;
                put(is_count, if is_count { value & 0x7f } else { value & 0x3f | (value & 0x40) << 8 });
            }
        }
    }

    /// Starts a cell, by the data of its code. It gives the attributes of its text and where that stands.
    pub(super) fn start_cell(&mut self, data: &[u8]) -> (u16, u8) {
        let table = &self.definition;
        let byte = |at: usize| data.get(at).copied().unwrap_or(0);
        let from = usize::from(byte(1)).min(MOST_COLUMNS);
        let span = usize::from(byte(2) & 0x3f).max(1);
        let &(_, attributes, place) = table.columns.get(from).unwrap_or(&(0, 0, 0));
        let of = |i: usize| self.row.borders.get(i).copied().unwrap_or(0);
        let (first, last) = (of(from), of(from + span - 1));
        let fill = if first & 0x4000 != 0 {
            let grey = (255 * (100 - u32::from(table.shade)) / 100) as u8;
            Color::Rgb(Rgb::from_bytes([grey; 3]))
        } else {
            Color::Auto
        };
        let cell = Cell {
            width: length(table.width(from, span)),
            join: match byte(2) & 0x80 != 0 {
                true => CellJoin::WithAbove,
                false if byte(3) > 1 => CellJoin::First,
                false => CellJoin::None,
            },
            borders: Sides {
                top: border(first),
                left: border(first >> 3),
                bottom: border(first >> 8),
                right: border(last >> 11),
            },
            fill,
            align: match byte(0) >> 2 & 3 {
                1 => VerticalAlign::Bottom,
                2 => VerticalAlign::Middle,
                _ => VerticalAlign::Top,
            },
            blocks: Vec::new(),
        };
        self.cell = Some((from, cell));
        let own = word(data, 8).filter(|_| byte(0) & 2 != 0);
        (own.unwrap_or(attributes), if byte(0) & 1 != 0 { byte(10) & 7 } else { place })
    }

    pub(super) fn end(self) -> Table {
        Table { rows: self.rows }
    }
}

/// A line of a cell, by its number in the lowest three bits.
fn border(style: u16) -> Option<Border> {
    let (kind, width) = match style & 7 {
        1 => (BorderKind::Single, 16),
        2 => (BorderKind::Double, 16),
        3 => (BorderKind::Dashed, 16),
        4 => (BorderKind::Dotted, 16),
        5 => (BorderKind::Single, 60),
        6 => (BorderKind::Single, 120),
        _ => return None,
    };
    Some(Border { kind, width: length(width), color: Color::Auto })
}

/// How wide each of some columns is as a cell: up to the start of the next one.
pub(super) fn cell_widths(columns: &[Edges]) -> impl Iterator<Item = i32> {
    let next = columns.iter().skip(1).map(|column| column[0]).chain(columns.last().map(|column| column[1]));
    columns.iter().zip(next).map(|(column, next)| (next - column[0]).max(0))
}

/// Whether a table is made of parallel columns like these.
pub(super) fn is_like(table: &Table, row: &Row) -> bool {
    table.rows.last().is_some_and(|last| {
        let is_bare = |cell: &Cell| cell.borders == Sides::default();
        last.left == row.left
            && last.padding == Sides::default()
            && last.cells.len() == row.cells.len()
            && last.cells.iter().zip(&row.cells).all(|(a, b)| a.width == b.width && is_bare(a))
    })
}
