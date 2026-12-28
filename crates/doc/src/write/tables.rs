//! Tables ([MS-DOC] 2.4.3 and 2.6.3): cells are paragraphs, and what a row is like stands at the mark behind it.

use std::collections::HashMap;

use docmeleon_core::{Color, Error, How, Length, What};
use docmeleon_text::{Alignment, Block, Border, Cell, CellJoin, Row, RowHeight, Sides, Table, VerticalAlign};
use docmeleon_word::shows;
use docmeleon_word::write::paras::{room, twips};

use super::Writer;
use super::said::{Said, color, line, old_shade, shade};
use super::story::End;

/// A row has no more cells.
const MOST: usize = 63;

/// A row with the places where its cells begin and end, in twips from the edge of the text.
struct Placed<'a> {
    row: &'a Row,
    cells: &'a [Cell],
    edges: Vec<i64>,
    joins: Vec<CellJoin>,
}

impl<'a> Writer<'a> {
    pub(super) fn table(&mut self, table: &'a Table) -> Result<(), Error> {
        let mut rows: Vec<Placed> = Vec::with_capacity(table.rows.len());
        for row in &table.rows {
            if row.cells.is_empty() {
                self.lose(What::Table, How::Dropped);
                continue;
            }
            let count = row.cells.len().min(MOST);
            if count < row.cells.len() {
                self.lose(What::Table, How::Approximated);
            }
            self.budget.work(row.cells.len())?;
            self.budget.memory(row.cells.len().saturating_mul(4 * size_of::<i64>()))?;
            rows.push(Placed {
                row,
                cells: &row.cells[..count],
                edges: edges(row, count),
                joins: Vec::new(),
            });
        }
        let below = self.join(&mut rows);
        self.tables += 1;
        for (r, placed) in rows.iter().enumerate() {
            for (c, cell) in placed.cells.iter().enumerate() {
                // Word shows nothing of the text of a cell that goes on one above it, so that it stands in that.
                let is_moved = placed.joins[c] == CellJoin::WithAbove && cell.blocks.iter().any(shows);
                let own = cell.blocks.iter().filter(|_| !is_moved);
                let more = below.get(&(r, c)).into_iter().flatten().flat_map(|cell| &cell.blocks);
                // What is in cells that there is no place for stands in the last one.
                let rest = placed.row.cells.iter().skip(if c + 1 == MOST { MOST } else { usize::MAX });
                let blocks: Vec<&'a Block> =
                    own.chain(more).chain(rest.flat_map(|cell| &cell.blocks)).collect();
                self.budget.memory(blocks.len() * size_of::<&Block>())?;
                self.blocks(&blocks, End::Cell)?;
            }
            let said = self.row(placed);
            self.tell();
            self.end_row(said)?;
        }
        self.tables -= 1;
        Ok(())
    }

    /// Finds which cells go on in the ones below them. Those that are said to be one with a cell that is not above them stand by
    /// themselves. The cells whose text is to stand in another, by the row and the place of that.
    fn join(&mut self, rows: &mut [Placed<'a>]) -> HashMap<(usize, usize), Vec<&'a Cell>> {
        let mut below: HashMap<(usize, usize), Vec<&'a Cell>> = HashMap::new();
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
                        None => self.lose(What::Table, How::Approximated),
                    }
                }
                placed.joins.push(join);
                places.push(place);
            }
            above = places;
        }
        below
    }

    /// What is said of a row at its end.
    fn row(&mut self, placed: &Placed) -> Said {
        let Placed { row, cells, edges, joins } = placed;
        let lost = &mut self.lost;
        let mut said = Said::default();
        let aligned = match row.alignment {
            Alignment::Center => 1,
            Alignment::Right => 2,
            _ => 0,
        };
        said.word(0x5400, aligned);
        said.word(0x548a, aligned);
        // The room between the texts of two cells is twice that at one side.
        let Sides { top, right, bottom, left } = row.padding;
        let gap = room(left);
        said.twips(0x9601, (edges[0] + gap).min(31_680));
        said.twips(0x9602, gap);
        // Word 97 knows no other room than that. A side that is said has a bit, and the unit is a twip.
        if row.padding != Sides::beside(left) {
            for (bit, length) in [top, left, bottom, right].into_iter().enumerate() {
                let [low, high] = (room(length) as u16).to_le_bytes();
                said.list(0xd634, &[0, 1, 1 << bit, 3, low, high]);
            }
        }
        let height = |length: Length| twips(length).max(1);
        match row.height {
            RowHeight::Auto => {}
            RowHeight::AtLeast(high) => said.twips(0x9407, height(high)),
            RowHeight::Exactly(high) => said.twips(0x9407, -height(high)),
        }
        // Word 97 cannot part a row that has joined cells.
        let has_joins = joins.iter().any(|join| *join != CellJoin::None);
        if row.keep_together || has_joins {
            said.byte(0x3403, 1);
            said.byte(0x3466, u8::from(row.keep_together));
        }
        if row.heading {
            said.byte(0x3404, 1);
        }

        // Where the cells begin and end, and twenty bytes for each; then its colours, which Word 97 does not know.
        let mut table = vec![cells.len() as u8];
        table.extend(edges.iter().flat_map(|edge| (*edge as i16).to_le_bytes()));
        let mut lines: [Vec<u8>; 4] = Default::default();
        for (cell, join) in cells.iter().zip(joins) {
            let join = match join {
                CellJoin::None => 0,
                CellJoin::First => 3,
                CellJoin::WithAbove => 1,
            };
            let align = match cell.align {
                VerticalAlign::Top => 0,
                VerticalAlign::Middle => 1,
                VerticalAlign::Bottom => 2,
            };
            table.extend((join << 5 | align << 7 | 3_u16 << 9).to_le_bytes());
            table.extend((twips(cell.width).max(1) as u16).to_le_bytes());
            let Sides { top, right, bottom, left } = cell.borders;
            for (border, colors) in [top, left, bottom, right].into_iter().zip(&mut lines) {
                table.extend(line(border, 0, What::Table, lost).0);
                let own = border.map_or(Color::Auto, |border| border.color);
                colors.extend(color(own, What::Table, &mut Vec::new()));
            }
        }
        said.0.extend(0xd608_u16.to_le_bytes());
        said.0.extend((table.len() as u16 + 1).to_le_bytes());
        said.0.extend(table);
        if cells.iter().any(|cell| cell.fill != Color::Auto) {
            let old: Vec<u8> = cells.iter().flat_map(|cell| old_shade(cell.fill).to_le_bytes()).collect();
            said.list(0xd609, &old);
            // Each says something of so many cells.
            for (code, cells) in [0xd612, 0xd616, 0xd60c].into_iter().zip(cells.chunks(22)) {
                let all: Vec<u8> =
                    cells.iter().flat_map(|cell| shade(cell.fill, What::Table, lost)).collect();
                said.list(code, &all);
            }
        }
        for (code, colors) in (0xd61a..).zip(lines) {
            said.list(code, &colors);
        }
        // Later versions say a line and its colour at once, for cells next to each other. LibreOffice knows only that.
        for bit in 0..4 {
            let side = |all: &Sides<Option<Border>>| [all.top, all.left, all.bottom, all.right][bit];
            let mut first = 0;
            for same in cells.chunk_by(|a, b| side(&a.borders) == side(&b.borders)) {
                let border = side(&same[0].borders);
                let next = first + same.len();
                if border.is_some_and(|border| border.color != Color::Auto) {
                    let mut all = vec![first as u8, next as u8, 1 << bit];
                    all.extend(line(border, 0, What::Table, &mut Vec::new()).1);
                    said.list(0xd62f, &all);
                }
                first = next;
            }
        }
        said
    }
}

/// Where the cells of a row begin and end. None is narrower than a twip.
fn edges(row: &Row, count: usize) -> Vec<i64> {
    let mut at = row.left;
    let mut edges = vec![twips(at)];
    for cell in &row.cells[..count] {
        at = at + cell.width;
        let last = edges[edges.len() - 1];
        edges.push(twips(at).max(last + 1));
    }
    edges
}
