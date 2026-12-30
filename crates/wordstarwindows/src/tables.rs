//! Tables: rows and columns are in one group, and the text of the cells in another.

use std::collections::HashSet;

use docmeleon_core::{Budget, Color, Error, How, Length, What};
use docmeleon_text::{Block, Border, Cell, CellJoin, Paragraph, Row, RowHeight, Sides, Table};

use crate::codes::{Code, Codes};
use crate::file::{Group, long, word};
use crate::frames::Frame;
use crate::read::Reader;
use crate::story::Room;
use crate::styles::{border, color, fill, length};

/// What the items of a grid say they are.
const COLUMN: u16 = 2;
const ROW: u16 = 3;
/// The item with the table itself.
const TABLE: u16 = 1;
/// How long an entry of the list of cells is.
const CELL: usize = 10;
/// The first cell of a row's list, and how many numbers each has there.
const CELLS: usize = 7;
const EACH: usize = 5;
/// Columns are not deeper in each other than this. The program has three levels.
const DEEPEST: usize = 8;

/// A column, or some of them with a heading together.
struct Column<'a> {
    item: u16,
    data: &'a [u8],
}

/// The rows and columns of a table.
struct Grid<'a> {
    group: Group<'a>,
    table: &'a [u8],
    columns: Vec<Column<'a>>,
    /// The columns that have no others in them, each with those that it is in, the outermost first.
    paths: Vec<Vec<usize>>,
    rows: Vec<&'a [u8]>,
    /// The colour of all lines.
    color: Color,
}

/// The text of the cells, and where in it each cell is.
struct Cells<'a> {
    text: Vec<u8>,
    list: &'a [u8],
}

/// A row, and what is around it.
struct Around<'a> {
    row: &'a [u8],
    left: Length,
    is_heading: bool,
    above: Option<Border>,
    below: Option<Border>,
}

/// The items of a kind that name each other from this one on.
fn chain<'a>(grid: Group<'a>, first: u16, kind: u16) -> impl Iterator<Item = (u16, &'a [u8])> {
    let mut seen = HashSet::new();
    let mut next = first;
    std::iter::from_fn(move || {
        let (number, data) = (next, grid.item(next).filter(|_| next != 0)?.data);
        if word(data, 2) != kind || !seen.insert(number) {
            return None;
        }
        next = word(data, 4);
        Some((number, data))
    })
}

impl Column<'_> {
    fn word(&self, at: usize) -> u16 {
        word(self.data, 2 * at)
    }
}

impl<'a> Grid<'a> {
    /// The grid in a group, if there is one.
    fn read(group: Group<'a>, budget: &mut Budget) -> Result<Option<Grid<'a>>, Error> {
        let Some(table) = group.item(TABLE).map(|item| item.data) else { return Ok(None) };
        budget.work(2 * usize::from(group.count))?;
        budget.memory(usize::from(group.count) * (size_of::<Column<'_>>() + 100))?;
        let columns: Vec<_> =
            chain(group, word(table, 32), COLUMN).map(|(item, data)| Column { item, data }).collect();
        let mut paths = Vec::new();
        for own in (0..columns.len()).filter(|&at| columns[at].word(9) == 0) {
            let mut path = vec![own];
            let mut parent = columns[own].word(4);
            while parent != 0 && path.len() < DEEPEST {
                budget.work(columns.len())?;
                let Some(around) = columns.iter().position(|other| other.item == parent) else { break };
                path.insert(0, around);
                parent = columns[around].word(4);
            }
            paths.push(path);
        }
        let rows: Vec<_> = chain(group, word(table, 28), ROW).map(|(_, data)| data).collect();
        let color = color([48, 49, 50].map(|at| table.get(at).copied().unwrap_or(0)));
        let is_there = !rows.is_empty() && !paths.is_empty();
        Ok(is_there.then_some(Grid { group, table, columns, paths, rows, color }))
    }

    /// The line whose thickness is at this number of an item.
    fn line(&self, data: &[u8], at: usize) -> Option<Border> {
        border(word(data, 2 * at), word(data, 2 * at + 2), self.color)
    }

    /// The line at the right of a column.
    fn right_of(&self, column: usize) -> Option<Border> {
        self.line(self.columns[column].data, 28)
    }

    /// The height of the cell of a row in a column as the program last showed it, and its number; 0 if there is none.
    fn cell(&self, row: &[u8], column: usize) -> (u16, usize) {
        let cells = self.group.item(word(row, 8)).map_or(&[][..], |item| item.data);
        let place = usize::from(self.columns[column].word(10)).saturating_sub(1);
        let about = 2 * (CELLS + EACH * place);
        (word(cells, about), usize::from(word(cells, about + 8)))
    }

    /// The room beside the text in the cells of a column.
    fn room(&self, path: &[usize]) -> [Length; 2] {
        path.last().map_or([Length::ZERO; 2], |&own| [6, 7].map(|at| length(self.columns[own].word(at))))
    }
}

impl Cells<'_> {
    /// Whether anything can be read in one of these cells.
    fn are_said(&self, mut numbers: impl Iterator<Item = usize>, budget: &mut Budget) -> Result<bool, Error> {
        let mut is_said = false;
        while let Some(number) = numbers.next().filter(|_| !is_said) {
            let text = self.text(number);
            budget.work(1 + text.len())?;
            let has_word = |code| matches!(code, Code::Letters(text) if text.iter().any(|&byte| byte > b' '));
            is_said = Codes::new(text).any(|(_, code)| has_word(code));
        }
        Ok(is_said)
    }

    /// The text of the cell with this number.
    fn text(&self, cell: usize) -> &[u8] {
        let entry = self.list.get(cell * CELL..).filter(|_| cell != 0).unwrap_or_default();
        let (start, len) = (long(entry, 0) as usize, usize::from(word(entry, 4)));
        let rest = self.text.get(start..).unwrap_or_default();
        &rest[..len.min(rest.len())]
    }
}

impl<'a> Reader<'a> {
    /// The table in a frame. Of one that goes on in other frames, all is in the first.
    pub(crate) fn table(&mut self, frame: &Frame, left: Length) -> Result<Vec<Block>, Error> {
        if !self.told.insert(frame.cells) {
            return Ok(Vec::new());
        }
        let cells = Cells { text: self.text_of(frame.cells)?, list: self.cell_list(frame.cells) };
        let grid = Grid::read(self.groups.get(&frame.grid).copied().unwrap_or_default(), &mut self.budget)?;
        let Some(grid) = grid.filter(|_| !cells.list.is_empty()) else {
            // Its text is there, but nothing that says which cell it is in.
            self.lose(What::Table, How::Replaced);
            let pieces = self.story(&cells.text, Room::default())?;
            return Ok(pieces.into_iter().map(|piece| Block::Paragraph(piece.paragraph)).collect());
        };
        if grid.paths.iter().any(|path| grid.room(path) != grid.room(&grid.paths[0])) {
            // All cells of a row have the same room.
            self.lose(What::Table, How::Approximated);
        }
        let [top, bottom] = [38, 43].map(|at| grid.line(grid.table, at));
        let headings = usize::from(word(grid.table, 36));
        let mut rows = Vec::new();
        let mut above = top;
        // A hidden row has no height. In a table that the program never showed, none has.
        let was_shown = grid.rows.iter().any(|row| word(row, 10) != 0);
        for (number, &row) in grid.rows.iter().enumerate() {
            self.budget.work(grid.paths.len())?;
            // A row that the program has only got ready has no cells.
            if grid.paths.iter().flatten().all(|&column| grid.cell(row, column).1 == 0) {
                continue;
            }
            if was_shown && word(row, 10) == 0 {
                let own = grid.paths.iter().flatten().map(|&column| grid.cell(row, column).1);
                if cells.are_said(own, &mut self.budget)? {
                    self.lose(What::Table, How::Dropped);
                }
                continue;
            }
            let below = if number + 1 == grid.rows.len() { bottom } else { grid.line(row, 14) };
            let around = Around { row, left, is_heading: number < headings, above, below };
            self.row(&grid, &cells, &around, &mut rows)?;
            above = below;
        }
        Ok(if rows.is_empty() { Vec::new() } else { vec![Block::Table(Table { rows })] })
    }

    /// The list that says where in the text of a table each cell is.
    fn cell_list(&self, cells: u16) -> &'a [u8] {
        let number = self.groups.get(&cells).map_or(0, |group| group.cells);
        self.cells.item(number).map_or(&[], |item| item.data)
    }

    /// A row. Where a heading stands over several columns, it is as many rows as there are levels of them.
    fn row(
        &mut self,
        grid: &Grid<'_>,
        cells: &Cells<'_>,
        around: &Around<'_>,
        rows: &mut Vec<Row>,
    ) -> Result<(), Error> {
        let row = around.row;
        // The heading over several columns has no height in a row that has none.
        let headings = grid.paths.iter().flat_map(|path| &path[..path.len() - 1]);
        let mut headings = headings.map(|&column| grid.cell(row, column));
        let is_deep = headings.clone().any(|(height, _)| height != 0)
            || cells.are_said(headings.by_ref().map(|(_, cell)| cell), &mut self.budget)?;
        let levels = if is_deep { grid.paths.iter().map(Vec::len).max().unwrap_or(1) } else { 1 };
        let mut rest = word(row, 10);
        let [left, right] = grid.room(&grid.paths[0]);
        let padding = Sides { top: length(word(row, 12)), right, bottom: length(word(row, 14)), left };
        for level in 0..levels {
            let mut own: Vec<Cell> = Vec::new();
            let mut last = None;
            let headings = grid.paths.iter().filter(|path| level + 1 < path.len());
            let high = headings.map(|path| grid.cell(row, path[level]).0).max();
            let high = high.filter(|_| level + 1 < levels).unwrap_or(rest).min(rest);
            rest -= high;
            let height = if high == 0 { RowHeight::Auto } else { RowHeight::AtLeast(length(high)) };
            for path in &grid.paths {
                let lowest = path[path.len() - 1];
                let column = if is_deep { path[level.min(path.len() - 1)] } else { lowest };
                let width = length(grid.columns[lowest].word(5));
                if last.replace(column) == Some(column)
                    && let Some(before) = own.last_mut()
                {
                    // One over several columns is as wide as all of them.
                    before.width = before.width + width;
                    before.borders.right = grid.right_of(lowest);
                    continue;
                }
                let join = match (level + 1).cmp(&path.len()) {
                    _ if !is_deep => CellJoin::None,
                    std::cmp::Ordering::Equal if level + 1 < levels => CellJoin::First,
                    std::cmp::Ordering::Greater => CellJoin::WithAbove,
                    _ => CellJoin::None,
                };
                let mut blocks = Vec::new();
                if join != CellJoin::WithAbove {
                    let pieces = self.story(cells.text(grid.cell(row, column).1), Room::default())?;
                    blocks.extend(pieces.into_iter().map(|piece| Block::Paragraph(piece.paragraph)));
                }
                if blocks.is_empty() {
                    blocks.push(Block::Paragraph(Paragraph::default()));
                }
                // The colour of the row counts, unless that is white.
                let fill = match fill(row, 20) {
                    Color::Auto => fill(grid.columns[column].data, 28),
                    color => color,
                };
                self.budget.memory(size_of::<Cell>() + size_of::<Block>())?;
                let inner = grid.right_of(column);
                let borders = Sides {
                    top: if level == 0 { around.above } else { inner },
                    right: grid.right_of(lowest),
                    bottom: if level + 1 == levels { around.below } else { inner },
                    left: None,
                };
                own.push(Cell { width, join, borders, fill, blocks, ..Cell::default() });
            }
            if let Some(last) = own.last_mut() {
                last.borders.right = grid.line(grid.table, 33);
            }
            let mut before = grid.line(grid.table, 28);
            for cell in &mut own {
                cell.borders.left = before;
                before = cell.borders.right;
            }
            self.budget.memory(size_of::<Row>())?;
            let (left, heading) = (around.left, around.is_heading);
            rows.push(Row { cells: own, left, height, padding, heading, ..Row::default() });
        }
        Ok(())
    }
}
