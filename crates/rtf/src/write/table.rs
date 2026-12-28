//! Tables.

use docmeleon_core::{Error, How, Length, What};
use docmeleon_text::{Alignment, Border, BorderKind, CellJoin, Row, RowHeight, Sides, Table, VerticalAlign};

use super::{EndWith, Writer, twips};

impl Writer<'_> {
    /// Writes a table that is the so-manieth in another.
    pub(super) fn table(&mut self, table: &Table, depth: usize) -> Result<(), Error> {
        let right_of = |row: &Row| row.cells.iter().fold(row.left, |right, cell| right + cell.width);
        let left = table.rows.iter().map(|row| row.left).min().unwrap_or_default();
        let right = table.rows.iter().map(right_of).max().unwrap_or_default();
        for row in &table.rows {
            let room = [twips(row.left - left), twips(right - right_of(row))];
            if row.cells.is_empty() {
                self.lose(What::Table, How::Dropped);
                continue;
            }
            self.budget.memory(row.cells.len().saturating_mul(256))?;
            self.budget.work(row.cells.len())?;
            // Of a table in a table the properties come after its cells, where old programs do not see them.
            if depth == 1 {
                self.row(row, room);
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
                self.row(row, room);
                self.out.word("nestrow");
                self.out.close();
            }
            self.out.line();
        }
        Ok(())
    }

    /// What is said of a row, with the room at its left and right that other rows of the table take.
    fn row(&mut self, row: &Row, room: [i32; 2]) {
        self.out.word("trowd");
        let Sides { top, right, bottom, left } = row.padding;
        self.out.number("trgaph", twips(left));
        if row.padding != Sides::beside(left) {
            // Only with a unit, here twips, does it hold.
            for (name, unit, room) in [
                ("trpaddl", "trpaddfl", left),
                ("trpaddt", "trpaddft", top),
                ("trpaddb", "trpaddfb", bottom),
                ("trpaddr", "trpaddfr", right),
            ] {
                self.out.number(name, twips(room));
                self.out.number(unit, 3);
            }
        }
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
        // Without it LibreOffice 26.2 forgets how the text of the last cell looks if another row goes on further.
        for (units, width, room) in
            [("trftsWidthB", "trwWidthB", room[0]), ("trftsWidthA", "trwWidthA", room[1])]
        {
            if room > 0 {
                self.out.number(units, 3);
                self.out.number(width, room);
            }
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

    pub(super) fn border(&mut self, word: &str, border: Border) {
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
