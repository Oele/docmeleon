//! Spreadsheets and databases.

use docmeleon_core::{Error, How, Length, What};
use docmeleon_text::{Alignment, Block, Cell, ParaProps, Paragraph, Row, Table};

use super::Reader;
use crate::file;
use crate::frame::{FORMS, FRAMES, LIBRARY, Link, NUMBER_CELL, OUTLINE, ROW, SHEET, TEXT_CELL};

/// How many letters wide a column is that has no width of its own.
const COLUMN: u16 = 9;

impl<'a> Reader<'a> {
    /// A spreadsheet, or a database, which has the names of its fields in its first row.
    pub(super) fn sheet(&mut self, sheet: &file::Block<'a>) -> Result<(), Error> {
        let widths = self.frames.widths(sheet);
        let forms = widths.and_then(|widths| self.frames.linked(&widths, Link::Parent));
        let forms = forms.filter(|forms| forms.kind == FORMS);
        if let Some(forms) = forms {
            self.forms(forms)?;
        }
        let mut rows: Vec<Vec<Option<file::Block<'a>>>> = Vec::new();
        for number in self.frames.numbers(sheet) {
            self.budget.memory(size_of::<Vec<Option<file::Block<'_>>>>())?;
            let mut cells = Vec::new();
            match self.take(number)? {
                Some(row) if row.kind == ROW => {
                    let numbers = self.frames.numbers(&row);
                    self.budget.memory(numbers.len() * size_of::<Option<file::Block<'_>>>())?;
                    for number in numbers {
                        cells.push(self.take(number)?.filter(|cell| cell.len > 0 || self.has_program(cell)));
                    }
                }
                Some(_) => self.lose(What::Damage, How::Dropped),
                None => {}
            }
            while cells.pop_if(|cell| cell.is_none()).is_some() {}
            rows.push(cells);
        }
        while rows.pop_if(|cells| cells.is_empty()).is_some() {}
        let columns = rows.iter().map(Vec::len).max().unwrap_or(0);
        if columns == 0 {
            return Ok(());
        }
        let mut letters = widths.into_iter().flat_map(|widths| self.frames.numbers(&widths));
        self.budget.memory(columns * size_of::<Length>())?;
        let mut is_used = vec![false; columns];
        for cells in &rows {
            is_used.iter_mut().zip(cells).for_each(|(is_used, cell)| *is_used |= cell.is_some());
        }
        let widths: Vec<Length> = (0..columns)
            .map(|at| match letters.next().unwrap_or(COLUMN) {
                // One that does not show. It is narrow if nothing is in it.
                0 if !is_used[at] => 1,
                0 => COLUMN,
                letters => letters.min(1000),
            })
            .map(|letters| self.sizes.column(letters))
            .collect();

        // Two tables would become one, and a table cannot say that it begins on a new page.
        let is_after_table = matches!(self.blocks.last(), Some(Block::Table(_)));
        if is_after_table || self.is_on_new_page && !self.blocks.is_empty() {
            self.push(Paragraph::default())?;
        }
        self.is_on_new_page = false;
        let mut table = Table::default();
        for (at, cells) in rows.iter().enumerate() {
            self.budget.memory(size_of::<Row>() + columns * (size_of::<Cell>() + size_of::<Block>()))?;
            let mut row = Row { heading: at == 0 && forms.is_some(), ..Row::default() };
            for (at, &width) in widths.iter().enumerate() {
                let blocks = match cells.get(at) {
                    Some(Some(cell)) => self.cell(cell)?,
                    _ => vec![Block::Paragraph(Paragraph::default())],
                };
                row.cells.push(Cell { width, blocks, ..Cell::default() });
            }
            table.rows.push(row);
        }
        self.budget.memory(size_of::<Block>())?;
        self.blocks.push(Block::Table(table));
        Ok(())
    }

    fn cell(&mut self, cell: &file::Block<'a>) -> Result<Vec<Block>, Error> {
        self.place = cell.place;
        let mut text = self.frames.text(cell);
        if self.has_program(cell) {
            self.lose(What::Field, if text.is_empty() { How::Dropped } else { How::Replaced });
        }
        let mut is_number = false;
        match cell.kind {
            TEXT_CELL => {}
            // What it shows has a space behind it if it is a number.
            NUMBER_CELL => {
                if let Some(number) = text.strip_suffix(b" ") {
                    (text, is_number) = (number, true);
                }
            }
            _ => {
                self.lose(What::Object, How::Dropped);
                text = &[];
            }
        }
        let alignment = match self.frames.edge(cell) {
            0 if is_number => Some(Alignment::Right),
            2 => Some(Alignment::Center),
            3 => Some(Alignment::Right),
            _ => None,
        };
        let mut blocks = Vec::new();
        for lines in self.paragraphs(cell, text, None)? {
            self.budget.memory(size_of::<Block>())?;
            let props = ParaProps { alignment, ..ParaProps::default() };
            blocks.push(Block::Paragraph(Paragraph {
                props,
                inlines: lines.inlines,
                ..Paragraph::default()
            }));
        }
        Ok(blocks)
    }

    /// Leaves out the frames in which a database shows its records one by one.
    fn forms(&mut self, forms: file::Block<'a>) -> Result<(), Error> {
        if !self.seen.insert(forms.number) {
            return Ok(());
        }
        if forms.len > 0 {
            self.lose(What::Object, How::Dropped);
        }
        let mut waiting = vec![forms];
        while let Some(frame) = waiting.pop() {
            if matches!(frame.kind, FORMS | FRAMES | OUTLINE | SHEET | ROW | LIBRARY) {
                for number in self.frames.numbers(&frame) {
                    self.budget.memory(size_of::<file::Block<'_>>())?;
                    waiting.extend(self.take(number)?);
                }
            }
        }
        Ok(())
    }
}
