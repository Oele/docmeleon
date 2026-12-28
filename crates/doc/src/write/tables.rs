//! Tables ([MS-DOC] 2.4.3 and 2.6.3): cells are paragraphs, and what a row is like stands at the mark behind it.

use docmeleon_core::{Color, Error, How, Length, What};
use docmeleon_text::{Alignment, Block, Border, CellJoin, RowHeight, Sides, Table, VerticalAlign};
use docmeleon_word::Lost;
use docmeleon_word::write::paras::{room, twips};
use docmeleon_word::write::tables::{Placed, blocks_of, join};

use super::Writer;
use super::said::{Said, color, line, old_shade, shade};
use super::story::End;

/// A row has no more cells.
const MOST: usize = 63;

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
            rows.push(Placed::new(row, count));
        }
        let mut lost = Lost::new();
        let below = join(&mut rows, &mut lost);
        lost.into_iter().for_each(|(what, how)| self.lose(what, how));
        self.tables += 1;
        for (r, placed) in rows.iter().enumerate() {
            for c in 0..placed.cells.len() {
                let mut blocks = blocks_of(placed, (r, c), &below);
                if c + 1 == MOST {
                    // What is in cells that there is no place for stands in the last one.
                    blocks.extend(placed.row.cells[MOST..].iter().flat_map(|cell| &cell.blocks));
                }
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
