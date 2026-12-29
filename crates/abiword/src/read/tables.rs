//! Tables: cells that say between which lines of a grid they are.

use docmeleon_core::{Error, How, Length, What};
use docmeleon_packing::units::length;
use docmeleon_packing::xml::{Element, Event, Xml};
use docmeleon_text::{Alignment, Block, Cell, CellJoin, Row, RowHeight, Sides, Table, VerticalAlign};

use super::Reader;
use super::story::Flow;
use crate::names::{Names, Of};
use crate::props::{Edges, color, pairs};

/// The room between the edge of a cell and its text in a table that does not say it.
const ROOM: Length = Length::twips(55);
/// No cell is narrower.
const NARROWEST: Length = Length::twips(20);

/// A cell and its place: from the first line of the grid to the last, to the right and down.
struct Placed {
    columns: [usize; 2],
    rows: [usize; 2],
    cell: Cell,
}

/// What a table says.
#[derive(Default)]
struct Grid {
    widths: Vec<Option<Length>>,
    heights: Vec<Option<Length>>,
    left: Length,
    /// The room between the edges of its cells and their text.
    padding: Option<Length>,
    edges: Edges,
    background: Option<docmeleon_core::Color>,
}

impl<'a> Reader<'a> {
    /// Reads a table up to its end.
    pub(super) fn table(
        &mut self,
        xml: &mut Xml<'a, Of>,
        element: &Element<'a, Of>,
        flow: &mut Flow,
        blocks: &mut Vec<Block>,
    ) -> Result<(), Error> {
        self.budget.depth(flow.depth + 1)?;
        let grid = self.grid(element.attr("props").unwrap_or_default())?;
        let padding = grid.padding.unwrap_or(ROOM);
        let mut cells: Vec<Placed> = Vec::new();
        while let Some(event) = xml.next() {
            match event {
                Event::Start(inner) if inner.known() == "cell" => {
                    let mut placed = self.place(&inner, &grid, cells.last());
                    let room = grid.room(placed.columns, flow.room);
                    let outer = std::mem::replace(&mut flow.room, room - padding - padding);
                    flow.depth += 1;
                    placed.cell.blocks = self.blocks(xml, flow)?;
                    flow.depth -= 1;
                    flow.room = outer;
                    self.budget.memory(2 * size_of::<Placed>())?;
                    cells.push(placed);
                }
                Event::Start(_) => {
                    self.lose(What::Unknown, How::Dropped);
                    xml.skip();
                }
                Event::Text(_) => {}
                Event::End => break,
            }
        }
        if let Some(table) = self.rows(cells, &grid, flow.room)? {
            blocks.push(Block::Table(table));
        }
        Ok(())
    }

    fn grid(&mut self, props: &str) -> Result<Grid, Error> {
        self.budget.memory(8 * props.len())?;
        // Lengths with a stroke after each.
        let lengths = |value: &str| -> Vec<Option<Length>> {
            let value = value.strip_suffix('/').unwrap_or(value);
            value.split('/').map(|side| length(side).filter(|side| *side > Length::ZERO)).collect()
        };
        let mut grid = Grid::default();
        for (name, value) in pairs(props) {
            match name {
                "table-column-props" => grid.widths = lengths(value),
                "table-row-heights" => grid.heights = lengths(value),
                "table-col-spacing" => grid.padding = length(value).filter(|room| *room >= Length::ZERO),
                "table-column-leftpos" => grid.left = length(value).unwrap_or_default(),
                "background-color" => grid.background = color(value),
                _ => {
                    grid.edges.take(name, value);
                }
            }
        }
        Ok(grid)
    }

    /// Where a cell is and what it looks like. One that does not say its place comes after the one before it.
    fn place(&mut self, element: &Element<Of>, grid: &Grid, before: Option<&Placed>) -> Placed {
        let mut edges = grid.edges;
        let mut fill = grid.background;
        let mut align = VerticalAlign::Top;
        let mut place = [None; 4];
        for (name, value) in pairs(element.attr("props").unwrap_or_default()) {
            let number = || value.parse::<usize>().ok();
            match name {
                "left-attach" => place[0] = number(),
                "right-attach" => place[1] = number(),
                "top-attach" => place[2] = number(),
                "bot-attach" => place[3] = number(),
                "background-color" | "bgcolor" => fill = color(value).or(fill),
                "vert-align" => {
                    // How much of the free room is above the text, of a hundred.
                    align = match number() {
                        Some(25..75) => VerticalAlign::Middle,
                        Some(75..) => VerticalAlign::Bottom,
                        _ => VerticalAlign::Top,
                    }
                }
                _ => {
                    edges.take(name, value);
                }
            }
        }
        let left = place[0].or(before.map(|before| before.columns[1])).unwrap_or(0);
        let top = place[2].or(before.map(|before| before.rows[0])).unwrap_or(0);
        let after = |end: Option<usize>, start: usize| end.unwrap_or(0).max(start.saturating_add(1));
        let borders = edges.sides.map(|edge| edge.border(true));
        let cell = Cell { borders, fill: fill.unwrap_or_default(), align, ..Cell::default() };
        Placed { columns: [left, after(place[1], left)], rows: [top, after(place[3], top)], cell }
    }

    /// Puts the cells in rows.
    fn rows(&mut self, mut cells: Vec<Placed>, grid: &Grid, room: Length) -> Result<Option<Table>, Error> {
        cells.sort_by_key(|cell| (cell.rows[0], cell.columns[0]));
        self.budget.work(cells.len().saturating_mul(16))?;
        self.budget.memory(cells.len() * 8 * size_of::<usize>())?;
        // Only the lines of the grid that a cell starts or ends at.
        let lines = |sides: fn(&Placed) -> [usize; 2]| {
            let mut lines: Vec<usize> = cells.iter().flat_map(sides).collect();
            lines.sort_unstable();
            lines.dedup();
            lines
        };
        let (columns, rows) = (lines(|cell| cell.columns), lines(|cell| cell.rows));
        if cells.is_empty() {
            return Ok(None);
        }
        let at = |lines: &[usize], line: usize| lines.partition_point(|known| *known < line);
        // How far down each column is taken.
        let mut taken = vec![0; columns.len()];
        let mut placed: Vec<Placed> = Vec::with_capacity(cells.len());
        for mut cell in cells {
            cell.columns = cell.columns.map(|line| at(&columns, line));
            cell.rows = cell.rows.map(|line| at(&rows, line));
            let [left, right] = cell.columns;
            self.budget.work(right - left)?;
            if taken[left..right].iter().any(|down| *down > cell.rows[0])
                && let Some(before) = placed.last_mut()
            {
                // Two cells in one place: their text comes after each other.
                before.cell.blocks.append(&mut cell.cell.blocks);
                self.lose(What::Table, How::Approximated);
                continue;
            }
            taken[left..right].fill(cell.rows[1]);
            placed.push(cell);
        }
        let widths = grid.widths_between(&columns, room);
        let mut table = Table::default();
        let mut next = placed.into_iter().peekable();
        let mut open: Vec<Placed> = Vec::new();
        for (at, line) in rows[..rows.len() - 1].iter().enumerate() {
            open.retain(|cell| cell.rows[1] > at);
            while let Some(cell) = next.next_if(|cell| cell.rows[0] == at) {
                open.push(cell);
            }
            open.sort_by_key(|cell| cell.columns[0]);
            let height = grid.heights.get(*line).copied().flatten();
            let mut row = Row {
                left: grid.left,
                alignment: Alignment::Left,
                height: height.map_or(RowHeight::Auto, RowHeight::AtLeast),
                padding: Sides::beside(grid.padding.unwrap_or(ROOM)),
                ..Row::default()
            };
            self.budget.work(open.len())?;
            let mut column = 0;
            let mut push = |budget: &mut docmeleon_core::Budget, cell: Cell| {
                budget.memory(2 * size_of::<Cell>())?;
                row.cells.push(cell);
                Ok::<(), Error>(())
            };
            let width =
                |from: usize, to: usize| widths[from..to].iter().fold(Length::ZERO, |sum, w| sum + *w);
            for cell in &mut open {
                let [left, right] = cell.columns;
                self.budget.work(right - column)?;
                if left > column {
                    let blocks = vec![Block::Paragraph(Default::default())];
                    self.budget.memory(size_of::<Block>())?;
                    push(&mut self.budget, Cell { width: width(column, left), blocks, ..Cell::default() })?;
                }
                let is_first = cell.rows[0] == at;
                let join = match (is_first, cell.rows[1] > at + 1) {
                    (true, true) => CellJoin::First,
                    (true, false) => CellJoin::None,
                    (false, _) => CellJoin::WithAbove,
                };
                let mut blocks = std::mem::take(&mut cell.cell.blocks);
                if !is_first {
                    self.budget.memory(size_of::<Block>())?;
                    blocks = vec![Block::Paragraph(Default::default())];
                }
                push(
                    &mut self.budget,
                    Cell { width: width(left, right), join, blocks, ..cell.cell.clone() },
                )?;
                column = right;
            }
            if row.cells.is_empty() {
                continue;
            }
            self.budget.memory(2 * size_of::<Row>())?;
            table.rows.push(row);
        }
        Ok(Some(table))
    }
}

impl Grid {
    /// How wide each place between two lines of the grid is.
    fn widths_between(&self, lines: &[usize], room: Length) -> Vec<Length> {
        let count = lines.last().map_or(1, |last| *last).max(1);
        let said = self.widths.iter().flatten().fold(Length::ZERO, |sum, width| sum + *width);
        let known = self.widths.iter().take(count).flatten().count();
        // What does not say it shares what is left.
        let rest =
            if count > known { (room - self.left - said).scaled(1, (count - known) as i64) } else { room };
        let width = |column: usize| self.widths.get(column).copied().flatten().unwrap_or(rest.max(NARROWEST));
        let between = |ends: &[usize]| {
            // Beyond those that are said, all are as wide.
            let end = ends[1].min(self.widths.len().max(ends[0] + 1));
            let sum = (ends[0]..end).fold(Length::ZERO, |sum, column| sum + width(column));
            sum + rest.max(NARROWEST).scaled((ends[1] - end).min(1000) as i64, 1)
        };
        lines.windows(2).map(between).collect()
    }

    fn room(&self, columns: [usize; 2], room: Length) -> Length {
        let sum = |widths: &[Option<Length>]| widths.iter().flatten().fold(Length::ZERO, |sum, w| sum + *w);
        let [left, right] = columns;
        self.widths.get(left..right).map(sum).filter(|sum| *sum > Length::ZERO).unwrap_or(room)
    }
}
