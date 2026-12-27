//! Tables.

use docmeleon_core::{Error, How, Length, What};
use docmeleon_text::{Alignment, Border, BorderKind, CellJoin, Row, RowHeight, Table, VerticalAlign};

use super::{EndWith, Writer, twips};

impl Writer<'_> {
    /// Writes a table that is the so-manieth in another.
    pub(super) fn table(&mut self, table: &Table, depth: usize) -> Result<(), Error> {
        for row in &table.rows {
            if row.cells.is_empty() {
                self.lose(What::Table, How::Dropped);
                continue;
            }
            self.budget.memory(row.cells.len().saturating_mul(256))?;
            self.budget.work(row.cells.len())?;
            // Of a table in a table the properties come after its cells, where old programs do not see them.
            if depth == 1 {
                self.row(row);
            }
            for cell in &row.cells {
                self.blocks(&cell.blocks, EndWith::Cell, depth)?;
            }
            if depth == 1 {
                self.out.word("row");
            } else {
                self.out.open();
                self.out.star();
                self.out.word("nesttableprops");
                self.row(row);
                self.out.word("nestrow");
                self.out.close();
            }
            self.out.line();
        }
        Ok(())
    }

    fn row(&mut self, row: &Row) {
        self.out.word("trowd");
        self.out.number("trgaph", twips(row.padding));
        self.out.number("trleft", twips(row.left));
        match row.alignment {
            Alignment::Left | Alignment::Justify => {}
            Alignment::Center => self.out.word("trqc"),
            Alignment::Right => self.out.word("trqr"),
        }
        match row.height {
            RowHeight::Auto => {}
            RowHeight::AtLeast(height) => self.out.number("trrh", twips(height).max(1)),
            RowHeight::Exactly(height) => self.out.number("trrh", -twips(height).max(1)),
        }
        if row.heading {
            self.out.word("trhdr");
        }
        if row.keep_together {
            self.out.word("trkeep");
        }
        let mut right: Length = row.left;
        for cell in &row.cells {
            match cell.join {
                CellJoin::None => {}
                CellJoin::First => self.out.word("clvmgf"),
                CellJoin::WithAbove => self.out.word("clvmrg"),
            }
            match cell.align {
                VerticalAlign::Top => {}
                VerticalAlign::Middle => self.out.word("clvertalc"),
                VerticalAlign::Bottom => self.out.word("clvertalb"),
            }
            let borders = &cell.borders;
            for (word, border) in [
                ("clbrdrt", borders.top),
                ("clbrdrl", borders.left),
                ("clbrdrb", borders.bottom),
                ("clbrdrr", borders.right),
            ] {
                if let Some(border) = border {
                    self.border(word, border);
                }
            }
            let fill = self.color(cell.fill);
            if fill != 0 {
                self.out.number("clcbpat", fill);
            }
            right = right + cell.width;
            self.out.number("cellx", twips(right));
        }
        self.out.line();
    }

    fn border(&mut self, word: &str, border: Border) {
        self.out.word(word);
        self.out.word(match border.kind {
            BorderKind::Double => "brdrdb",
            BorderKind::Dotted => "brdrdot",
            BorderKind::Dashed => "brdrdash",
            _ => "brdrs",
        });
        self.out.number("brdrw", twips(border.width));
        let color = self.color(border.color);
        if color != 0 {
            self.out.number("brdrcf", color);
        }
    }
}
