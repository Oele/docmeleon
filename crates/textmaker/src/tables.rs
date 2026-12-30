//! Tables.

use docmeleon_core::{Color, Error, How, Length, What};
use docmeleon_text::{Cell, CellJoin, Row, RowHeight, Sides, Table};

use crate::file::Version;
use crate::lines::Around;
use crate::read::Reader;
use crate::story::{Grid, GridCell};

impl<'a> Reader<'a> {
    /// A table. `edge` is where the left edge of the text is on the page, if that is known.
    pub(crate) fn table(
        &mut self,
        grid: &Grid<'a>,
        edge: Option<Length>,
        depth: usize,
    ) -> Result<Table, Error> {
        // The wide versions count from the edge of the text.
        let edge = if self.formats.version.is_wide() { Some(Length::ZERO) } else { edge };
        let mut table = Table::default();
        let last = grid.rows.len().saturating_sub(1);
        for (at, row) in grid.rows.iter().enumerate() {
            let above = at.checked_sub(1).map(|at| &grid.rows[at].cells[..]).unwrap_or_default();
            let below = grid.rows.get(at + 1).map(|row| &row.cells[..]).unwrap_or_default();
            let Some(first) = row.cells.first() else { continue };
            self.budget.memory(size_of::<Row>() + row.cells.len() * size_of::<Cell>())?;
            let [left, top, right, bottom] = first.padding.map(|side| self.formats.length(side.into()));
            let mut new = Row {
                left: edge.map_or(Length::ZERO, |edge| self.formats.length(first.left.into()) - edge),
                height: match row.height {
                    0 => RowHeight::Auto,
                    height => RowHeight::AtLeast(self.formats.length(height.into())),
                },
                padding: Sides { top, right, bottom, left },
                ..Row::default()
            };
            for (number, cell) in row.cells.iter().enumerate() {
                // One without a text goes on from the cell above it.
                let is_same = |other: &&GridCell<'_>| other.left == cell.left && other.width == cell.width;
                let has_above = above.get(number).filter(is_same).is_some();
                let goes_on = below.get(number).filter(is_same).is_some_and(|below| below.story.is_none());
                let join = match cell.story {
                    None if has_above => CellJoin::WithAbove,
                    _ if goes_on => CellJoin::First,
                    _ => CellJoin::None,
                };
                let edges = [at == 0, at == last, number == 0, number + 1 == row.cells.len()];
                let around = self.around(grid, cell, edges);
                if around.is_near {
                    self.lose(What::Table, How::Approximated);
                }
                let blocks = match &cell.story {
                    Some(story) => self.story(story, depth + 1)?,
                    None => Vec::new(),
                };
                new.cells.push(Cell {
                    width: self.formats.length(cell.width.into()),
                    join,
                    borders: around.sides,
                    fill: around.fill.map_or(Color::Auto, Color::Rgb),
                    blocks,
                    ..Cell::default()
                });
            }
            table.rows.push(new);
        }
        Ok(table)
    }

    /// The lines and the shade of a cell, which is at the edges of the table that `edges` says: above, below, left and right.
    fn around(&self, grid: &Grid<'_>, cell: &GridCell<'_>, edges: [bool; 4]) -> Around {
        let lines = self.formats.lines();
        if self.formats.version > Version::First {
            return lines.of_cell(self.formats.cell(cell.look));
        }
        /// Behind the four lines and a word comes that of all cells within.
        const WITHIN: usize = 2 * 17;
        let [top, bottom, left, right] = std::array::from_fn(|side| {
            if edges[side] {
                lines.line(grid.lines, side).0
            } else {
                lines.line(grid.lines.get(WITHIN..).unwrap_or_default(), 0).0
            }
        });
        Around { sides: Sides { top, right, bottom, left }, ..Around::default() }
    }
}
