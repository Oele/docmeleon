//! Tables: each row is a line, with tabs where its cells begin.

use docmeleon_text::Cell;

use super::*;

impl<'a> Writer<'a> {
    pub(super) fn table(&mut self, table: &'a Table) -> Result<(), Error> {
        self.lose(What::Table, How::Approximated);
        for row in &table.rows {
            self.budget.work(1 + row.cells.len())?;
            let mut pieces = Vec::new();
            let ends = self.row(row, &mut pieces)?;
            let Page { width, margins, gutter, .. } = self.page;
            let room = width - margins.left - margins.right - gutter;
            let wide = ends.last().copied().unwrap_or_default();
            let left = match row.alignment {
                Along::Center => Length::from_smallest((room - wide).smallest() / 2),
                Along::Right => room - wide,
                _ => row.left,
            };
            let widow_control = Some(self.out.widow_control);
            let props = ParaProps { left: Some(left), widow_control, ..ParaProps::default() };
            let mut ruler = self.ruler_of(&props, biggest(&pieces));
            let stops = ends[..ends.len().saturating_sub(1)].iter().map(|&end| ruler::stop(left + end));
            let stops = stops.flatten().take(Ruler::MOST_STOPS);
            ruler.stops = stops.map(|at| Stop { at, ..Stop::default() }).collect();
            let mark = pieces.iter().rev().find_map(Piece::look).unwrap_or(self.usual());
            self.pieces(pieces, &ruler, plain(mark))?;
            self.paragraph += 1;
        }
        Ok(())
    }

    /// The pieces of a row, and how far from its left edge each of its cells ends.
    fn row(&mut self, row: &'a Row, out: &mut Vec<Piece>) -> Result<Vec<Length>, Error> {
        let was_in_cell = std::mem::replace(&mut self.in_cell, true);
        let mut ends = Vec::new();
        let mut end = Length::ZERO;
        for (number, cell) in row.cells.iter().enumerate() {
            if number > 0 {
                let look = out.iter().rev().find_map(Piece::look).unwrap_or(self.usual());
                // The cells of a table in a cell are parted by spaces.
                add(out, if was_in_cell { b" " } else { b"\t" }, plain(look));
            }
            self.cell(cell, out)?;
            end = end + cell.width;
            ends.push(end);
        }
        self.in_cell = was_in_cell;
        Ok(ends)
    }

    fn cell(&mut self, cell: &'a Cell, out: &mut Vec<Piece>) -> Result<(), Error> {
        self.enter()?;
        for (number, block) in cell.blocks.iter().enumerate() {
            self.budget.work(1)?;
            let look = out.iter().rev().find_map(Piece::look).filter(|_| number > 0);
            if let Some(look) = look {
                add(out, b" ", plain(look));
            }
            match block {
                Block::Paragraph(p) => {
                    self.inlines(p.typed_label(), p.style, out)?;
                    self.inlines(&p.inlines, p.style, out)?;
                }
                Block::Table(table) => {
                    for row in &table.rows {
                        self.row(row, out)?;
                    }
                }
            }
        }
        self.depth -= 1;
        Ok(())
    }

    /// The look of text that nothing is said of.
    fn usual(&mut self) -> Look {
        self.look(&CharProps::default(), None, None, false)
    }
}

/// The look of a letter among signs that stand for something else.
fn plain(look: Look) -> Look {
    Look { is_special: false, ..look }
}
