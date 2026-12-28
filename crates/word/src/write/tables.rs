//! Tables: where the cells of their rows stand, and which of them are one with those below.

use std::collections::HashMap;

use docmeleon_core::{Budget, Error, How, What};
use docmeleon_text::{Block, Cell, CellJoin, Row, Table};

use super::paras::twips;
use crate::{Lost, shows};

/// A row has no more cells: Word takes a .docx with more of them for damaged.
const MOST: usize = 63;

/// A row with the places where its cells begin and end, in twips from the edge of the text.
pub struct Placed<'a> {
    /// The row itself.
    pub row: &'a Row,
    /// Those of its cells that are in the file.
    pub cells: &'a [Cell],
    /// Where each cell begins, and where the last one ends.
    pub edges: Vec<i64>,
    /// How each is joined to those above and below it, once that is found.
    pub joins: Vec<CellJoin>,
}

impl<'a> Placed<'a> {
    /// A row of which the first `count` cells are in the file. None is narrower than a twip.
    fn new(row: &'a Row, count: usize) -> Placed<'a> {
        let cells = &row.cells[..count];
        let mut at = row.left;
        let mut edges = vec![twips(at)];
        for cell in cells {
            at = at + cell.width;
            let last = edges[edges.len() - 1];
            edges.push(twips(at).max(last + 1));
        }
        Placed { row, cells, edges, joins: Vec::new() }
    }
}

/// The cells whose text is to stand in another, by the row and the place of that.
pub type Below<'a> = HashMap<(usize, usize), Vec<&'a Cell>>;

/// The rows of a table that are in the file, and what stands in other cells than in the document.
pub fn place<'a>(
    table: &'a Table,
    lost: &mut Lost,
    budget: &mut Budget,
) -> Result<(Vec<Placed<'a>>, Below<'a>), Error> {
    let mut rows: Vec<Placed> = Vec::with_capacity(table.rows.len());
    for row in &table.rows {
        if row.cells.is_empty() {
            lost.push((What::Table, How::Dropped));
            continue;
        }
        if row.cells.len() > MOST {
            lost.push((What::Table, How::Approximated));
        }
        budget.work(row.cells.len())?;
        budget.memory(row.cells.len().saturating_mul(4 * size_of::<i64>()))?;
        rows.push(Placed::new(row, row.cells.len().min(MOST)));
    }
    let below = join(&mut rows, lost);
    Ok((rows, below))
}

/// Finds which cells go on in the ones below them. Those that are said to be one with a cell that is not above them stand by
/// themselves.
fn join<'a>(rows: &mut [Placed<'a>], lost: &mut Lost) -> Below<'a> {
    let mut below = Below::new();
    // Of the row above, where each cell's text stands.
    let mut above: Vec<(usize, usize)> = Vec::new();
    for r in 0..rows.len() {
        let (before, rest) = rows.split_at_mut(r);
        let placed = &mut rest[0];
        let mut places = Vec::with_capacity(placed.cells.len());
        for (c, cell) in placed.cells.iter().enumerate() {
            let mut place = (r, c);
            let mut join = if cell.join == CellJoin::First { CellJoin::First } else { CellJoin::None };
            if cell.join == CellJoin::WithAbove {
                let over = before.last_mut().and_then(|over| {
                    let at = over.edges.binary_search(&placed.edges[c]).ok()?;
                    (over.edges.get(at + 1) == placed.edges.get(c + 1)).then_some((over, at))
                });
                match over {
                    Some((over, at)) => {
                        if over.joins[at] == CellJoin::None {
                            over.joins[at] = CellJoin::First;
                        }
                        (join, place) = (CellJoin::WithAbove, above[at]);
                        if cell.blocks.iter().any(shows) {
                            below.entry(place).or_default().push(cell);
                        }
                    }
                    None => lost.push((What::Table, How::Approximated)),
                }
            }
            placed.joins.push(join);
            places.push(place);
        }
        above = places;
    }
    below
}

/// What stands in the cell at this row and place. Word shows nothing of the text of one that goes on one above it, so that it stands
/// in that. What is in cells that there is no place for stands in the last one.
pub fn blocks_of<'a>(placed: &Placed<'a>, at: (usize, usize), below: &Below<'a>) -> Vec<&'a Block> {
    let cell = &placed.cells[at.1];
    let is_moved = placed.joins[at.1] == CellJoin::WithAbove && cell.blocks.iter().any(shows);
    let own = cell.blocks.iter().filter(|_| !is_moved);
    let more = below.get(&at).into_iter().flatten().flat_map(|cell| &cell.blocks);
    let is_last = at.1 + 1 == placed.cells.len();
    let rest = placed.row.cells[placed.cells.len()..].iter().filter(|_| is_last);
    own.chain(more).chain(rest.flat_map(|cell| &cell.blocks)).collect()
}

#[cfg(test)]
mod tests {
    use docmeleon_core::Length;
    use docmeleon_text::{Inline, Paragraph};

    use super::*;

    #[test]
    fn cells_that_go_down() {
        let cell = |text: &str, width: i64, join: CellJoin| {
            let inlines = if text.is_empty() { Vec::new() } else { vec![Inline::text(text)] };
            let blocks = vec![Block::Paragraph(Paragraph { inlines, ..Paragraph::default() })];
            Cell { width: Length::points(width), join, blocks, ..Cell::default() }
        };
        let row = |cells: Vec<Cell>| Row { cells, ..Row::default() };
        let rows = [
            row(vec![cell("a", 10, CellJoin::None), cell("b", 20, CellJoin::First)]),
            row(vec![cell("c", 10, CellJoin::WithAbove), cell("", 20, CellJoin::WithAbove)]),
            row(vec![cell("d", 10, CellJoin::WithAbove), cell("e", 21, CellJoin::WithAbove)]),
        ];
        let mut placed: Vec<Placed> = rows.iter().map(|row| Placed::new(row, 2)).collect();
        assert_eq!(placed[0].edges, [0, 200, 600]);
        let mut lost = Lost::new();
        let below = join(&mut placed, &mut lost);
        // The last cell is wider than the one above it.
        assert_eq!(lost, [(What::Table, How::Approximated)]);
        use CellJoin::{First, None, WithAbove};
        assert_eq!(placed[0].joins, [First, First]);
        assert_eq!(placed[1].joins, [WithAbove, WithAbove]);
        assert_eq!(placed[2].joins, [WithAbove, None]);
        let count = |r: usize, c: usize| blocks_of(&placed[r], (r, c), &below).len();
        assert_eq!([count(0, 0), count(0, 1), count(1, 0), count(1, 1), count(2, 1)], [3, 1, 0, 1, 1]);
    }
}
