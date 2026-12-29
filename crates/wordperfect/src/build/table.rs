//! Tables, and columns next to each other.

use std::rc::Rc;

use docmeleon_core::{Color, Length};
use docmeleon_text::*;

use super::state::length;
use super::story::{Columns, Edges};

/// What codes say of the table that starts after them.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Definition {
    pub(crate) alignment: Alignment,
    /// Its left edge, from that of the paper, if it stands at the left; 0 for that of the text.
    pub(crate) left: i32,
    pub(crate) columns: Vec<TableColumn>,
    /// How grey a cell with a shade is in WordPerfect 5, in percents.
    pub(crate) shade: u8,
    /// How many rows are shown again on each page.
    pub(crate) headings: usize,
    /// The lines of cells that say none, where cells say that: those from left to right and those down, those around the table if
    /// that has others, and what is behind the cells.
    pub(crate) across: Option<Border>,
    pub(crate) down: Option<Border>,
    pub(crate) around: Sides<Option<Option<Border>>>,
    pub(crate) fill: Color,
}

/// A column of a table.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct TableColumn {
    pub(crate) width: i32,
    /// The room in each cell.
    pub(crate) padding: Sides<i32>,
    /// The attributes of its text, and where that stands.
    pub(crate) attributes: u16,
    pub(crate) place: u8,
}

impl Definition {
    pub(crate) fn width(&self, from: usize, count: usize) -> i32 {
        self.columns.iter().skip(from).take(count).map(|column| column.width).sum()
    }

    fn padding(&self, column: usize) -> Sides<i32> {
        self.columns.get(column).map(|column| column.padding).unwrap_or_default()
    }
}

/// A row that is not done yet.
#[derive(Default)]
pub(crate) struct NewRow {
    pub(crate) height: RowHeight,
    pub(crate) is_heading: bool,
    /// Of each column the lines around it, as a file of WordPerfect 5 has them.
    pub(crate) borders: Vec<u16>,
    /// How many columns its cells have taken in WordPerfect 6 and later, and what they say of their lines.
    pub(crate) columns: usize,
    pub(crate) lines: Vec<CellLines>,
    pub(crate) cells: Vec<Cell>,
}

/// What a cell says of the lines around it, in all but WordPerfect 5.
#[derive(Clone, Copy, Debug)]
pub(crate) struct CellLines {
    /// The first of its columns, and the one after them.
    pub(crate) from: usize,
    pub(crate) to: usize,
    /// It is in a cell that started above it.
    pub(crate) is_below: bool,
    /// Of each side nothing, or a line, or that there is none.
    pub(crate) sides: Sides<Option<Option<Border>>>,
}

/// What a cell says of a line at one of its sides, if there is a cell.
type Side = Option<Option<Option<Border>>>;

/// A table that is not done yet.
pub(crate) struct TableFrame {
    pub(crate) definition: Rc<Definition>,
    /// The left edge of the text around it.
    edge: i32,
    rows: Vec<Row>,
    /// What the cells of these rows say of their lines, if they do.
    lines: Vec<Vec<CellLines>>,
    /// Of each column, how many rows below this one the cell in it takes too, where such rows do not say it.
    below: Vec<u16>,
    pub(crate) row: NewRow,
    /// The cell that the text is in now, and the first of its columns.
    cell: Option<(usize, Cell)>,
}

/// Something that text is in, with the text that came before it.
pub(crate) enum Frame {
    Table { table: Box<TableFrame>, before: Vec<Block>, alignment: Alignment },
    Parallel { columns: Rc<Columns>, cells: Vec<Cell>, before: Vec<Block> },
}

impl TableFrame {
    pub(crate) fn new(definition: Rc<Definition>, edge: i32) -> TableFrame {
        TableFrame {
            definition,
            edge,
            rows: Vec::new(),
            lines: Vec::new(),
            below: Vec::new(),
            row: NewRow::default(),
            cell: None,
        }
    }

    pub(crate) fn has_cell(&self) -> bool {
        self.cell.is_some()
    }

    /// The edges of the text in the cell.
    pub(crate) fn edges(&self) -> Edges {
        let table = &self.definition;
        let (from, count) = self.cell.as_ref().map_or((0, 1), |(from, _)| (*from, self.span(*from)));
        let left = table.left + table.width(0, from);
        let (first, last) = (table.padding(from).left, table.padding(from + count - 1).right);
        [left + first, (left + table.width(from, count) - last).max(left + first)]
    }

    /// How many columns the cell has that is open now. Its width tells.
    fn span(&self, from: usize) -> usize {
        let Some((_, cell)) = &self.cell else { return 1 };
        let count = self.definition.columns.len().saturating_sub(from).max(1);
        (1..=count).find(|&n| length(self.definition.width(from, n)) == cell.width).unwrap_or(1)
    }

    /// Ends the cell, with this text.
    pub(crate) fn end_cell(&mut self, blocks: Vec<Block>) {
        if let Some((_, cell)) = self.cell.take() {
            self.row.cells.push(Cell { blocks, ..cell });
        }
    }

    /// Ends the row, if there is one.
    pub(crate) fn end_row(&mut self) {
        let row = std::mem::take(&mut self.row);
        if row.cells.is_empty() {
            return;
        }
        if !row.lines.is_empty() || !self.lines.is_empty() {
            self.lines.push(row.lines);
        }
        let table = &self.definition;
        let alignment = table.alignment;
        self.rows.push(Row {
            cells: row.cells,
            alignment,
            left: if alignment == Alignment::Left && table.left > 0 {
                length(table.left - self.edge)
            } else {
                Length::ZERO
            },
            height: row.height,
            padding: table.padding(0).map(length),
            heading: row.is_heading || self.rows.len() < table.headings,
            keep_together: false,
        });
    }

    /// Starts a cell, in this column.
    pub(crate) fn start_cell(&mut self, from: usize, cell: Cell) {
        self.cell = Some((from, cell));
    }

    /// The cell that is open.
    pub(crate) fn cell(&mut self) -> Option<&mut Cell> {
        self.cell.as_mut().map(|(_, cell)| cell)
    }

    /// The cell that was started last takes so many columns more, and so many rows below this one.
    pub(crate) fn grow(&mut self, columns: u16, rows: u16) {
        let Some((from, cell)) = &mut self.cell else { return };
        let to = (*from + 1 + usize::from(columns)).min(self.definition.columns.len()).max(*from + 1);
        cell.width = length(self.definition.width(*from, to - *from));
        if rows > 0 {
            cell.join = CellJoin::First;
            self.below.resize(self.below.len().max(to), 0);
            self.below[*from..to].fill(rows);
        }
        self.row.columns = to;
        if let Some(lines) = self.row.lines.last_mut() {
            lines.to = to;
        }
    }

    /// Puts the cells in the row that are below others and that the file does not have, up to the next column without one. It gives
    /// how many that were.
    pub(crate) fn cover(&mut self) -> usize {
        let mut count = 0;
        loop {
            let from = self.row.columns;
            if self.below.get(from).is_none_or(|&rows| rows == 0) {
                return count;
            }
            let above = self.lines.last().and_then(|row| row.iter().find(|cell| cell.from == from));
            let to = above.map_or(from + 1, |cell| cell.to).min(self.below.len()).max(from + 1);
            self.below[from..to].iter_mut().for_each(|rows| *rows = rows.saturating_sub(1));
            self.row.cells.push(Cell {
                width: length(self.definition.width(from, to - from)),
                join: CellJoin::WithAbove,
                blocks: vec![Block::Paragraph(Paragraph::default())],
                ..Cell::default()
            });
            self.row.lines.push(CellLines { from, to, is_below: true, sides: Sides::default() });
            self.row.columns = to;
            count += 1;
        }
    }

    pub(crate) fn end(mut self) -> Table {
        for (r, row) in self.rows.iter_mut().enumerate() {
            let Some(lines) = self.lines.get(r) else { break };
            // Those above and below it.
            let above = r.checked_sub(1).map(|r| &self.lines[r][..]);
            let below = self.lines.get(r + 1).map(|lines| &lines[..]);
            for (i, (cell, own)) in row.cells.iter_mut().zip(lines).enumerate() {
                let table = &*self.definition;
                let beside = |i: Option<usize>| i.and_then(|i| lines.get(i));
                let (left, right) = (beside(i.checked_sub(1)), beside(Some(i + 1)));
                // WordPerfect goes by what the cell says that is right of a line, or below it.
                let line = |second: Side, first: Side, outer: Option<Option<Border>>, inner| {
                    let edge = if second.is_none() || first.is_none() { outer } else { None };
                    second.flatten().or(first.flatten()).or(edge).unwrap_or(inner)
                };
                let (sides, across, down) = (&table.around, table.across, table.down);
                let of = |cell: &CellLines| cell.sides;
                cell.borders = Sides {
                    left: line(Some(own.sides.left), left.map(|cell| cell.sides.right), sides.left, down),
                    right: line(right.map(|cell| cell.sides.left), Some(own.sides.right), sides.right, down),
                    top: own.along(above, |own, above| match own.is_below {
                        true => None,
                        false => {
                            line(Some(own.sides.top), above.map(|cell| of(cell).bottom), sides.top, across)
                        }
                    }),
                    bottom: own.along(below, |own, below| match below {
                        Some(below) if below.is_below => None,
                        _ => {
                            line(below.map(|cell| of(cell).top), Some(own.sides.bottom), sides.bottom, across)
                        }
                    }),
                };
            }
        }
        Table { rows: self.rows }
    }
}

impl CellLines {
    /// The line between the cell and the row next to it, if it is one all along it. What is only along a part of it, the cells of
    /// that row have.
    fn along(
        &self,
        row: Option<&[CellLines]>,
        line: impl Fn(&CellLines, Option<&CellLines>) -> Option<Border>,
    ) -> Option<Border> {
        let Some(row) = row else { return line(self, None) };
        let mut all = (self.from..self.to)
            .map(|column| line(self, row.iter().find(|cell| (cell.from..cell.to).contains(&column))));
        let first = all.next()?;
        first.filter(|_| all.all(|line| line == first))
    }
}

/// How wide each of some columns is as a cell: up to the start of the next one.
pub(crate) fn cell_widths(columns: &[Edges]) -> impl Iterator<Item = i32> {
    let next = columns.iter().skip(1).map(|column| column[0]).chain(columns.last().map(|column| column[1]));
    columns.iter().zip(next).map(|(column, next)| (next - column[0]).max(0))
}

/// Whether a table is made of parallel columns like these.
pub(crate) fn is_like(table: &Table, row: &Row) -> bool {
    table.rows.last().is_some_and(|last| {
        let is_bare = |cell: &Cell| cell.borders == Sides::default();
        last.left == row.left
            && last.padding == Sides::default()
            && last.cells.len() == row.cells.len()
            && last.cells.iter().zip(&row.cells).all(|(a, b)| a.width == b.width && is_bare(a))
    })
}
