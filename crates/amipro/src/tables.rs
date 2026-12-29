//! Tables.

use docmeleon_core::{Color, Error, Length, Rgb};
use docmeleon_text::{Alignment, Block, Cell, CellJoin, Paragraph, Row, RowHeight, Sides, Table};

use crate::codes::number;
use crate::file::{self, Node};
use crate::pages::is_blank;
use crate::read::{Flow, Reader};
use crate::styles;

/// Bits of a table.
const HEIGHT_OF_TEXT: i64 = 1;
const IN_THE_MIDDLE: i64 = 4;
/// Bits of a cell.
const JOINED: i64 = 128;
const FIRST: i64 = 256;
const SHADED: i64 = 512;

/// More than the program can have.
const MOST_ROWS: i64 = 4000;
const MOST_COLUMNS: i64 = 250;

/// The numbers on a line.
fn numbers<const N: usize>(line: &[u8]) -> [i64; N] {
    let mut out = [0; N];
    let words = line.split(|&byte| byte == b' ').filter(|word| !word.is_empty());
    for (out, word) in out.iter_mut().zip(words) {
        *out = number(word);
    }
    out
}

/// How long each row or column is, and the room between it and the next.
fn sizes(node: Option<&Node<'_>>, count: usize, usual: [i64; 2]) -> Vec<[Length; 2]> {
    let mut sizes = vec![usual; count];
    for line in node.map_or(&[][..], |node| &node.values) {
        let [at, size, room] = numbers(line);
        if let Some(own) = usize::try_from(at).ok().and_then(|at| sizes.get_mut(at)) {
            *own = [size, room];
        }
    }
    sizes.into_iter().map(|size| size.map(|n| Length::twips(n.clamp(0, 31_680)))).collect()
}

/// A cell of the grid: which of the file's cells it is, and the first of those that it is one with, with how many rows and columns
/// they have.
#[derive(Clone, Copy, Default)]
struct Place {
    cell: Option<usize>,
    joined: Option<([usize; 2], [usize; 2])>,
}

impl<'a> Reader<'a> {
    /// A table. `left` is where it starts, from the edge of the text.
    pub(crate) fn table(
        &mut self,
        node: &'a Node<'a>,
        left: Length,
        flow: &Flow,
    ) -> Result<Option<Table>, Error> {
        let [rows, columns, height, row_room, width, column_room, options] = numbers(node.words(0));
        if !(1..=MOST_ROWS).contains(&rows) || !(1..=MOST_COLUMNS).contains(&columns) {
            self.damage();
            return Ok(None);
        }
        let (rows, columns) = (rows as usize, columns as usize);
        self.budget.memory(
            (rows * columns).saturating_mul(size_of::<Place>() + size_of::<Cell>() + size_of::<Block>()),
        )?;
        self.budget.work(rows * columns)?;
        let heights = sizes(node.child("h"), rows, [height, row_room]);
        let widths = sizes(node.child("w"), columns, [width, column_room]);
        let cells = node.child("data").map_or(&[][..], |data| &data.cells);
        let grid = self.grid(cells, rows, columns)?;

        let mut table = Table { rows: Vec::with_capacity(rows) };
        for (r, [height, _]) in heights.iter().enumerate() {
            let half = |room: i64| Length::twips(room.clamp(0, 2880)).scaled(1, 2);
            let mut row = Row {
                alignment: if options & IN_THE_MIDDLE != 0 { Alignment::Center } else { Alignment::Left },
                left: if options & IN_THE_MIDDLE != 0 { Length::ZERO } else { left },
                height: match *height {
                    Length::ZERO => RowHeight::Auto,
                    height if options & HEIGHT_OF_TEXT != 0 => RowHeight::AtLeast(height),
                    height => RowHeight::Exactly(height),
                },
                padding: Sides {
                    left: half(column_room),
                    right: half(column_room),
                    top: half(row_room),
                    bottom: half(row_room),
                },
                ..Row::default()
            };
            let mut c = 0;
            while c < columns {
                let (from, [down, across]) = grid[r * columns + c].joined.unwrap_or(([r, c], [1, 1]));
                let mut cell = Cell {
                    join: match down {
                        1 => CellJoin::None,
                        _ if from[0] == r => CellJoin::First,
                        _ => CellJoin::WithAbove,
                    },
                    ..Cell::default()
                };
                for [width, room] in &widths[c..c + across] {
                    cell.width = cell.width + *width + *room;
                }
                let of = |r: usize, c: usize| grid[r * columns + c].cell.map(|at| &cells[at]);
                let first = of(from[0], from[1]);
                self.look_of_cell(&mut cell, first, |down_by, across_by| {
                    of(from[0] + down_by * (down - 1), from[1] + across_by * (across - 1))
                });
                if let Some(text) = first.filter(|_| from == [r, c]) {
                    cell.blocks = self.inside_cell(text, flow)?;
                }
                if cell.blocks.is_empty() {
                    cell.blocks.push(Block::Paragraph(Paragraph::default()));
                }
                row.cells.push(cell);
                c += across;
            }
            table.rows.push(row);
        }
        Ok(Some(table))
    }

    /// Puts the cells where they are.
    fn grid(&mut self, cells: &[file::Cell<'a>], rows: usize, columns: usize) -> Result<Vec<Place>, Error> {
        let mut grid = vec![Place::default(); rows * columns];
        let place = |values: &[i64; 12]| {
            let row = usize::try_from(values[0]).ok().filter(|&row| row < rows)?;
            let column = usize::try_from(values[1]).ok().filter(|&column| column < columns)?;
            Some([row, column])
        };
        for (at, cell) in cells.iter().enumerate() {
            match place(&cell.values) {
                Some([r, c]) if grid[r * columns + c].cell.is_none() => {
                    grid[r * columns + c].cell = Some(at);
                }
                _ => self.damage(),
            }
        }
        for cell in cells.iter().filter(|cell| cell.values[2] & (JOINED | FIRST) == JOINED | FIRST) {
            let Some([r, c]) = place(&cell.values) else { continue };
            let size = |value: i64, most: usize| usize::try_from(value).unwrap_or(1).clamp(1, most);
            let (down, across) = (size(cell.values[3], rows - r), size(cell.values[4], columns - c));
            if down * across == 1 {
                continue;
            }
            self.budget.work(down * across)?;
            let places = || (r..r + down).flat_map(|r| (c..c + across).map(move |c| r * columns + c));
            if places().any(|at| grid[at].joined.is_some()) {
                self.damage();
                continue;
            }
            for at in places() {
                grid[at].joined = Some(([r, c], [down, across]));
            }
        }
        Ok(grid)
    }

    /// The lines around a cell and the colour behind it. `at_end` gives the first of its cells, or those at its last row or column.
    fn look_of_cell<'c>(
        &mut self,
        cell: &mut Cell,
        first: Option<&file::Cell<'a>>,
        at_end: impl Fn(usize, usize) -> Option<&'c file::Cell<'a>>,
    ) where
        'a: 'c,
    {
        // Four bits for each side, from the lowest: left, right, top and bottom.
        let line = |cell: Option<&file::Cell<'a>>, side: u32| {
            cell.and_then(|cell| styles::border(cell.values[6] >> (4 * side) & 0xf, Color::Auto))
        };
        cell.borders = Sides {
            left: line(first, 0),
            right: line(first, 1).or_else(|| line(at_end(0, 1), 1)),
            top: line(first, 2),
            bottom: line(first, 3).or_else(|| line(at_end(1, 0), 3)),
        };
        let Some(first) = first else { return };
        let [shade, color] = [first.values[5], first.values[9]];
        if first.values[2] & SHADED != 0 && (shade, color) != (0, 0) {
            cell.fill = match styles::color(color) {
                Color::Auto => Color::Rgb(Rgb::from_bytes([0; 3])),
                color => color,
            };
        }
    }

    /// What is in a cell.
    fn inside_cell(&mut self, cell: &file::Cell<'a>, flow: &Flow) -> Result<Vec<Block>, Error> {
        let mut blocks = Vec::new();
        if let Some(mut text) = cell.text {
            blocks = self.story(&mut text, &mut flow.inner())?;
        }
        if let Some(at) = cell.frame() {
            let inside = self.frame_in_cell(at, flow)?;
            if is_blank(&blocks) {
                blocks.clear();
            }
            blocks.extend(inside);
        }
        Ok(blocks)
    }
}
