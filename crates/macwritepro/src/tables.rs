//! Tables: frames with a frame for each cell in them.

use std::collections::HashMap;

use docmeleon_core::{Color, Error, How, Length, Rgb, What};
use docmeleon_text::{
    Alignment, Block, Border, BorderKind, Cell, CellJoin, ParaProps, Paragraph, Row, RowHeight, Sides, Table,
};

use crate::chars::{color, is_seen};
use crate::file::{self, Edge, Frame, Shows};
use crate::read::{Of, Placed, Reader};

/// How thick lines are by their numbers, in quarters of a point.
const WIDTHS: [i64; 6] = [0, 0, 1, 4, 8, 16];

/// A cell, and over how many rows and columns it goes.
struct At<'a> {
    frame: &'a Frame,
    cell: &'a file::Cell,
    rows: usize,
    columns: usize,
}

/// The cells by their first row and column.
type Cells<'a> = HashMap<(usize, usize), At<'a>>;

impl<'a> Reader<'a> {
    /// The table in a frame, in a paragraph that stands like this. None if there are no cells.
    pub(crate) fn table(
        &mut self,
        table: Placed<'a>,
        ruler: &ParaProps,
        of: Of,
    ) -> Result<Option<Table>, Error> {
        let Shows::Table { rows, columns } = table.frame.shows else { return Ok(None) };
        let [rows, columns] = [rows, columns].map(usize::from);
        let cells = self.cells(table, [rows, columns])?;
        if cells.is_empty() {
            self.lose(What::Table, How::Dropped);
            return Ok(None);
        }
        if table.frame.line.is_shown() || table.frame.fill.is_some_and(is_seen) {
            self.lose(What::Table, How::Approximated);
        }
        let model = Row {
            left: ruler.left.unwrap_or(Length::ZERO),
            alignment: match ruler.alignment {
                Some(Alignment::Justify) | None => Alignment::Left,
                Some(alignment) => alignment,
            },
            padding: cells
                .get(&(1, 1))
                .map(|at| sides(at.frame.room, |side| side.max(Length::ZERO)))
                .unwrap_or_default(),
            ..Row::default()
        };
        // For each column the row where the cell in it begins that goes on from above.
        self.budget.memory(columns * size_of::<Option<usize>>())?;
        let mut above: Vec<Option<usize>> = vec![None; columns + 1];
        let mut made = Table { rows: Vec::new() };
        for number in 1..=rows {
            self.budget.memory(size_of::<Row>())?;
            self.budget.work(columns)?;
            let mut row = model.clone();
            let mut column = 1;
            while column <= columns {
                let goes_on = |&first: &usize| number < first + cells[&(first, column)].rows;
                let old = above[column].filter(goes_on);
                let first = old.unwrap_or(number);
                let Some(at) = cells.get(&(first, column)) else {
                    // Nothing says what is here.
                    column += 1;
                    continue;
                };
                above[column] = Some(first);
                if let (1, Some(height)) = (at.rows, at.cell.height) {
                    row.height = RowHeight::AtLeast(height.max(Length::ZERO));
                }
                self.budget.memory(size_of::<Cell>())?;
                row.cells.push(self.cell(at, old.is_some(), of)?);
                column += at.columns;
            }
            if !row.cells.is_empty() {
                made.rows.push(row);
            }
        }
        Ok(Some(made))
    }

    /// Finds the cells of a table with so many rows and columns.
    fn cells(&mut self, table: Placed<'a>, [rows, columns]: [usize; 2]) -> Result<Cells<'a>, Error> {
        self.budget.memory(table.within.len().saturating_mul(2 * size_of::<((usize, usize), At<'_>)>()))?;
        let mut cells = Cells::new();
        let mut damaged = 0;
        for frame in table.within {
            // What else is here stands in the text of a cell.
            let Shows::Cell(cell) = &frame.shows else { continue };
            if frame.depth != table.frame.depth.saturating_add(1) {
                continue;
            }
            let [[first, last], [from, to]] = [cell.rows, cell.columns].map(|ends| ends.map(usize::from));
            let is_there = (1..=last).contains(&first) && (1..=to).contains(&from);
            if is_there && last <= rows && to <= columns && !cells.contains_key(&(first, from)) {
                let at = At { frame, cell, rows: last - first + 1, columns: to - from + 1 };
                cells.insert((first, from), at);
            } else {
                damaged += 1;
            }
        }
        self.damage(damaged);
        Ok(cells)
    }

    /// A cell in one of its rows; in all but the first it only goes on.
    fn cell(&mut self, at: &At<'_>, goes_on: bool, of: Of) -> Result<Cell, Error> {
        let [_, left, _, right] = at.frame.edges;
        let join = match (goes_on, at.rows) {
            (true, _) => CellJoin::WithAbove,
            (false, 1) => CellJoin::None,
            (false, _) => CellJoin::First,
        };
        let mut blocks = match at.frame.block {
            Some(block) if !goes_on => self.story(block, of)?,
            _ => Vec::new(),
        };
        if blocks.is_empty() {
            blocks.push(Block::Paragraph(Paragraph::default()));
        }
        let mut fill = Color::Auto;
        if let Some(number) = at.frame.fill.filter(|&fill| is_seen(fill)) {
            match color(number) {
                Some(Color::Auto) => fill = Color::Rgb(Rgb::from_bytes([0; 3])),
                Some(color) => fill = color,
                None => self.lose(What::Table, How::Approximated),
            }
        }
        let borders = sides(at.cell.lines, |line| self.border(line));
        Ok(Cell { width: right - left, join, borders, fill, blocks, ..Cell::default() })
    }

    fn border(&mut self, edge: Edge) -> Option<Border> {
        if !edge.is_shown() {
            return None;
        }
        let quarters = WIDTHS.get(usize::from(edge.width)).copied();
        if quarters.is_none() || !matches!(edge.kind, 1 | 2) {
            self.lose(What::Table, How::Approximated);
        }
        Some(Border {
            kind: if edge.kind > 1 { BorderKind::Double } else { BorderKind::Single },
            width: Length::points(1).scaled(quarters.unwrap_or(4), 4),
            color: color(edge.color).unwrap_or_default(),
        })
    }
}

/// From the order of the file: top, left, bottom, right.
fn sides<T, U>([top, left, bottom, right]: [T; 4], mut each: impl FnMut(T) -> U) -> Sides<U> {
    Sides { top: each(top), left: each(left), bottom: each(bottom), right: each(right) }
}
