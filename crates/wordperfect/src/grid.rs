//! Rows of cells of any width, as cells between columns that all rows have.

use docmeleon_core::{Budget, Error, Length};
use docmeleon_text::*;

use crate::build::state::UNIT;

/// Edges that are so near to each other are one.
const NEAR: i32 = 12;

fn units(length: Length) -> i32 {
    length.in_units(UNIT).clamp(-0xffff, 0xffff) as i32
}

/// The cells of a table in their places.
pub(crate) struct Grid<'a> {
    /// The edges of the columns, from the left edge of the text.
    pub(crate) edges: Vec<i32>,
    pub(crate) places: Vec<Vec<Place<'a>>>,
    /// How many things are not where they were.
    pub(crate) lost: u32,
}

/// A cell in its place.
pub(crate) struct Place<'a> {
    pub(crate) from: usize,
    pub(crate) span: usize,
    /// None for a place where the row has no cell.
    pub(crate) cell: Option<&'a Cell>,
    /// Those below it that are one with it.
    pub(crate) more: Vec<&'a Cell>,
    pub(crate) rows: usize,
    pub(crate) is_below: bool,
}

impl<'a> Grid<'a> {
    /// Puts the cells of these rows in their places. Text for which there is no column is with the cell before it.
    pub(crate) fn new(rows: &[&'a Row], most_columns: usize, budget: &mut Budget) -> Result<Grid<'a>, Error> {
        let mut lost = 0;
        let count: usize = rows.iter().map(|row| row.cells.len() + 1).sum();
        budget.work(count)?;
        budget.memory(count * (size_of::<i32>() + size_of::<Place<'_>>()))?;
        let mut all: Vec<i32> = Vec::with_capacity(count);
        for row in rows {
            let mut at = row.left;
            all.push(units(at));
            for cell in &row.cells {
                at = at + cell.width;
                all.push(units(at));
            }
        }
        all.sort_unstable();
        all.dedup();
        let mut near = NEAR;
        loop {
            // The first of some that are near each other counts for all.
            all.dedup_by(|b, a| *b - *a < near);
            if all.len() <= most_columns + 1 {
                break;
            }
            near *= 2;
        }
        if near > NEAR {
            lost += 1;
        }
        if all.len() < 2 {
            all.push(all[0] + 100);
        }
        let place_of = |at: i32| all.partition_point(|&edge| edge <= at).saturating_sub(1);

        let mut places: Vec<Vec<Place<'a>>> = Vec::with_capacity(rows.len());
        for (r, row) in rows.iter().enumerate() {
            let mut here: Vec<Place<'a>> = Vec::with_capacity(row.cells.len());
            let empty = |from: usize, to: usize| Place {
                from,
                span: to - from,
                cell: None,
                more: Vec::new(),
                rows: 1,
                is_below: false,
            };
            let mut at = row.left;
            let mut next = place_of(units(at));
            if next > 0 {
                here.push(empty(0, next));
            }
            let most = all.len() - 1;
            // Cells without a column, whose text comes before that of the next one that has one.
            let mut waiting: Vec<&Cell> = Vec::new();
            for (i, cell) in row.cells.iter().enumerate() {
                at = at + cell.width;
                // Each has a column at least, and leaves one for each of those after it.
                let after = row.cells.len() - 1 - i;
                let end = place_of(units(at)).max(next + 1).min(most.saturating_sub(after));
                if end <= next {
                    // There is no column left: its text goes on in the last one.
                    lost += 1;
                    match here.last_mut().filter(|last| last.cell.is_some()) {
                        Some(last) => last.more.push(cell),
                        None if is_empty(cell) => {}
                        None => waiting.push(cell),
                    }
                    continue;
                }
                waiting.push(cell);
                let mut cells = std::mem::take(&mut waiting).into_iter();
                let mut place = Place { cell: cells.next(), ..empty(next, end) };
                place.more.extend(cells);
                if cell.join == CellJoin::WithAbove
                    && let Some(top) = joined(&mut places, r, next, end)
                {
                    top.rows += 1;
                    let cells = place.cell.into_iter().chain(place.more.drain(..));
                    top.more.extend(cells.filter(|cell| !is_empty(cell)));
                    place.is_below = true;
                }
                here.push(place);
                next = end;
            }
            if let Some(last) = here.last_mut().filter(|_| !waiting.is_empty()) {
                let mut cells = waiting.into_iter();
                last.cell = cells.next();
                last.more.extend(cells);
            }
            if next < most {
                here.push(empty(next, most));
            }
            places.push(here);
        }
        Ok(Grid { edges: all, places, lost })
    }
}

/// Whether there is no text in a cell.
pub(crate) fn is_empty(cell: &Cell) -> bool {
    cell.blocks.iter().all(|block| matches!(block, Block::Paragraph(p) if p.is_empty()))
}

/// The first of the cells above that one with these edges in the next row goes on with.
fn joined<'p, 'a>(
    places: &'p mut [Vec<Place<'a>>],
    row: usize,
    from: usize,
    to: usize,
) -> Option<&'p mut Place<'a>> {
    let mut at = row.checked_sub(1)?;
    loop {
        let i = places[at].iter().position(|place| place.from == from && place.from + place.span == to)?;
        if !places[at][i].is_below {
            // Text may only be in the place of a cell.
            return Some(&mut places[at][i]).filter(|place| place.cell.is_some());
        }
        at = at.checked_sub(1)?;
    }
}
