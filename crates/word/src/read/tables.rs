//! Tables: the lines, colours and looks that cells get from the style of their table, by where they stand in it.
//!
//! Word keeps those of a whole table, of its first row, of every second row and so on apart. In the model each cell has its own.

use docmeleon_core::{Color, Length};
use docmeleon_text::{Border, Row, Sides};

use super::chars::Chars;
use super::paras::Paras;
use super::styles::Look;
use crate::{mirrored, shows};

/// How many parts of a table a style can have looks for: all of it, the odd and the even bands of columns, the same of rows, the first
/// and the last column, the first and the last row, and the last and the first cell of the first row and of the last one. Of two that
/// a cell is in, the later one counts.
pub const PARTS: usize = 13;
/// The part that is all of the table.
pub const WHOLE: usize = 0;

/// A line as a file says it: also that there is none.
pub type Line = Option<Border>;

/// Lines at the top, right, bottom and left, and the level and upright ones between cells.
pub type Lines = [Option<Line>; 6];

/// Puts lines over others: where they say nothing, the others stay.
pub fn put_over(lines: &mut Lines, over: &Lines) {
    lines.iter_mut().zip(over).for_each(|(line, over)| *line = over.or(*line));
}

/// What a style says of a part of a table.
#[derive(Clone, Debug, Default)]
pub struct Part {
    /// The lines of its cells.
    pub lines: Lines,
    /// Their colour.
    pub fill: Option<Color>,
    /// How characters look in them.
    pub chars: Chars,
    /// How paragraphs do.
    pub paras: Paras,
}

/// What a style says of the cells of a table.
#[derive(Clone, Debug, Default)]
pub struct Parts {
    /// What it says of each part.
    pub parts: [Part; PARTS],
    /// How many rows and columns make a band.
    pub bands: [Option<usize>; 2],
}

impl Parts {
    /// Puts what another style says over it.
    pub fn put_over(&mut self, over: &Parts) {
        for (part, over) in self.parts.iter_mut().zip(&over.parts) {
            put_over(&mut part.lines, &over.lines);
            part.fill = over.fill.or(part.fill);
            (part.chars, part.paras) = (over.chars.over(&part.chars), over.paras.over(&part.paras));
        }
        self.bands = [0, 1].map(|k| over.bands[k].or(self.bands[k]));
    }

    /// What it says of a cell.
    pub fn of(&self, place: &Place) -> InCell {
        let mut cell = InCell::default();
        let bands = self.bands.map(|n| n.unwrap_or(1));
        for (k, part) in self.parts.iter().enumerate() {
            let Some(of) = place.sides(k, bands) else { continue };
            cell.parts |= 1 << k;
            cell.sides = pick(&part.lines, of, cell.sides);
            cell.fill = part.fill.or(cell.fill);
        }
        cell
    }

    /// What it says of text in a cell that is in these parts, by their bits. It gets this number if it says something.
    pub fn look(&self, parts: u32, number: usize) -> Look {
        let mut look = Look::default();
        for part in (0..PARTS).filter(|k| parts & 1 << k != 0).map(|k| &self.parts[k]) {
            (look.chars, look.paras) = (part.chars.over(&look.chars), part.paras.over(&look.paras));
        }
        if look.chars != Chars::default() || look.paras != Paras::default() {
            look.number = number;
        }
        look
    }
}

/// What a cell gets from its table.
#[derive(Debug, Default)]
pub struct InCell {
    /// The parts of the style that it is in, by their bits.
    pub parts: u32,
    /// The lines at its top, right, bottom and left.
    pub sides: [Option<Line>; 4],
    /// Its colour.
    pub fill: Option<Color>,
}

impl InCell {
    /// Puts over its lines what the table itself says of all its cells.
    pub fn put_lines(&mut self, place: &Place, lines: &Lines) {
        self.sides = pick(lines, place.in_whole(), self.sides);
    }

    /// Its lines, with what the cell says itself.
    pub fn borders(&self, own: &[Option<Line>]) -> Sides<Line> {
        let [top, right, bottom, left] = [0, 1, 2, 3].map(|side| own[side].or(self.sides[side]).flatten());
        Sides { top, right, bottom, left }
    }
}

/// Where a cell is in its table.
#[derive(Debug)]
pub struct Place {
    /// Its row, and the last one.
    pub row: (usize, usize),
    /// Its first column.
    pub column: usize,
    /// Whether it is the first and the last of its row.
    pub ends: (bool, bool),
    /// Which parts of the style the table wants: the first row, the last row, the first and the last column, bands of rows and of
    /// columns.
    pub look: [bool; 6],
}

impl Place {
    /// Whether its top, right, bottom and left are sides of the table.
    fn in_whole(&self) -> [bool; 4] {
        let ((row, last), (first, end)) = (self.row, self.ends);
        [row == 0, end, row == last, first]
    }

    /// Whether the cell is in one of the [`PARTS`], and then whether its top, right, bottom and left are sides of that. `bands` says how
    /// many rows and columns make a band.
    fn sides(&self, part: usize, bands: [usize; 2]) -> Option<[bool; 4]> {
        let ((row, last), (first, end)) = (self.row, self.ends);
        let [first_row, last_row, first_column, last_column, rows, columns] = self.look;
        let in_first_row = first_row && row == 0;
        let in_last_row = last_row && row == last && row > 0;
        let (in_first, in_last) = (first_column && first, last_column && end && !first);
        // The bands begin after the first row and column where these have looks of their own.
        let band = |at: usize, after: bool, size: usize| {
            let at = at.checked_sub(usize::from(after))?;
            Some((at / size % 2, at % size == 0, (at + 1) % size == 0))
        };
        let of_row = band(row, first_row, bands[0]).filter(|_| rows && !in_last_row);
        let of_column = band(self.column, first_column, bands[1]).filter(|_| columns && !in_last);
        let all = [true; 4];
        match part {
            WHOLE => Some(self.in_whole()),
            1 | 2 => {
                let (which, left, right) = of_column?;
                (which == part - 1).then_some([row == 0, right || end, row == last, left])
            }
            3 | 4 => {
                let (which, top, bottom) = of_row?;
                (which == part - 3).then_some([top, end, bottom || row == last, first])
            }
            5 => in_first.then_some([row == 0, true, row == last, true]),
            6 => in_last.then_some([row == 0, true, row == last, true]),
            7 => in_first_row.then_some([true, end, true, first]),
            8 => in_last_row.then_some([true, end, true, first]),
            9 => (in_first_row && in_last).then_some(all),
            10 => (in_first_row && in_first).then_some(all),
            11 => (in_last_row && in_last).then_some(all),
            _ => (in_last_row && in_first).then_some(all),
        }
    }
}

/// The lines of a cell by those of a part of the table it is in, over the ones it has.
fn pick(lines: &Lines, sides: [bool; 4], under: [Option<Line>; 4]) -> [Option<Line>; 4] {
    [0, 1, 2, 3].map(|side| lines[if sides[side] { side } else { 4 + side % 2 }].or(under[side]))
}

/// The room above, at the right of, below and at the left of the text in the cells of a row, and whether it is the same in all of them,
/// as it is in the model. `row` is that of cells that say nothing of it.
pub fn padding(row: [Length; 4], cells: impl Iterator<Item = [Option<Length>; 4]>) -> (Sides<Length>, bool) {
    let mut cells = cells.map(|cell| [0, 1, 2, 3].map(|side| cell[side].unwrap_or(row[side])));
    let own = cells.next().unwrap_or(row);
    let [top, right, bottom, left] = own;
    (Sides { top, right, bottom, left }, cells.all(|cell| cell == own))
}

/// Makes one cell of those that go on the one before them.
pub fn join_across(row: &mut Row, goes_across: &[bool]) {
    if !goes_across.contains(&true) {
        return;
    }
    for (cell, goes_across) in std::mem::take(&mut row.cells).into_iter().zip(goes_across) {
        match row.cells.last_mut().filter(|_| *goes_across) {
            Some(first) => {
                first.width = first.width + cell.width;
                first.borders.right = cell.borders.right;
                if cell.blocks.iter().any(shows) {
                    first.blocks.extend(cell.blocks);
                }
            }
            None => row.cells.push(cell),
        }
    }
}

/// Puts the cells of a row that goes from right to left in the order in which they are seen.
pub fn turn(row: &mut Row) {
    row.cells.reverse();
    for cell in &mut row.cells {
        std::mem::swap(&mut cell.borders.left, &mut cell.borders.right);
    }
    row.alignment = mirrored(row.alignment);
}

#[cfg(test)]
mod tests {
    use docmeleon_core::Rgb;

    use super::*;

    #[test]
    fn the_parts_that_a_cell_is_in() {
        let parts = |row: usize, column: usize, look: [bool; 6]| {
            let place = Place { row: (row, 3), column, ends: (column == 0, column == 2), look };
            Parts::default().of(&place).parts
        };
        let all = [true; 6];
        // The first cell of the first row, one in the second band of rows, and the last cell.
        assert_eq!(parts(0, 0, all), 1 << WHOLE | 1 << 5 | 1 << 7 | 1 << 10);
        assert_eq!(parts(2, 1, all), 1 << WHOLE | 1 << 1 | 1 << 4);
        assert_eq!(parts(3, 2, all), 1 << WHOLE | 1 << 6 | 1 << 8 | 1 << 11);
        assert_eq!(parts(0, 0, [false; 6]), 1 << WHOLE);
    }

    #[test]
    fn lines_around_and_between() {
        let line = |blue: u8| {
            let color = Color::Rgb(Rgb::from_bytes([0, 0, blue]));
            Some(Some(Border { color, ..Border::default() }))
        };
        let lines: Lines = [1, 2, 3, 4, 5, 6].map(line);
        let place = Place { row: (0, 1), column: 0, ends: (true, false), look: [false; 6] };
        let mut cell = InCell::default();
        cell.put_lines(&place, &lines);
        assert_eq!(cell.sides, [line(1), line(6), line(5), line(4)]);
        let own = [None, Some(None), None, None];
        assert_eq!(cell.borders(&own).right, None);
    }
}
