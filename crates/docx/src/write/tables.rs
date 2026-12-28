//! Tables. Word has the columns of the whole table, and says of each cell how many of them it goes over; in the document each row
//! stands by itself.

use docmeleon_core::{Color, Error, How, Length, What};
use docmeleon_text::{Alignment, CellJoin, Row, RowHeight, Sides, Table, VerticalAlign};
use docmeleon_word::Lost;
use docmeleon_word::write::paras::{room, twips};
use docmeleon_word::write::tables::{Below, Placed, blocks_of, join};

use super::Writer;
use super::properties::{alignment, border, put, shade};

impl<'a> Writer<'a> {
    pub(super) fn table(&mut self, table: &'a Table) -> Result<(), Error> {
        let mut rows: Vec<Placed> = Vec::with_capacity(table.rows.len());
        for row in &table.rows {
            if row.cells.is_empty() {
                self.lose(What::Table, How::Dropped);
                continue;
            }
            self.budget.work(row.cells.len())?;
            self.budget.memory(row.cells.len().saturating_mul(4 * size_of::<i64>()))?;
            rows.push(Placed::new(row, row.cells.len()));
        }
        let Some(first) = rows.first().map(|placed| placed.row) else {
            return Ok(());
        };
        let mut lost = Lost::new();
        let below = join(&mut rows, &mut lost);
        lost.into_iter().for_each(|(what, how)| self.lose(what, how));
        let mut columns: Vec<i64> = rows.iter().flat_map(|placed| placed.edges.iter().copied()).collect();
        columns.sort_unstable();
        columns.dedup();
        let (left, right) = (columns[0], columns[columns.len() - 1]);

        let out = &mut self.part.text;
        put!(out, "<w:tbl><w:tblPr><w:tblW w:w=\"{}\" w:type=\"dxa\"/>", right - left);
        let aligned = of_row(first);
        if aligned != Alignment::Left {
            put!(out, "<w:jc w:val=\"{}\"/>", alignment(aligned));
        }
        let indent = left + if self.layout.has_tables_out() { room(first.padding.left) } else { 0 };
        put!(out, "<w:tblInd w:w=\"{indent}\" w:type=\"dxa\"/><w:tblLayout w:type=\"fixed\"/>");
        put!(out, "<w:tblCellMar>{}</w:tblCellMar></w:tblPr><w:tblGrid>", margins(first));
        for pair in columns.windows(2) {
            put!(out, "<w:gridCol w:w=\"{}\"/>", pair[1] - pair[0]);
        }
        out.push_str("</w:tblGrid>");
        for (r, placed) in rows.iter().enumerate() {
            self.row(placed, r, first, &columns, &below)?;
        }
        self.part.text.push_str("</w:tbl>");
        self.pay()
    }

    fn row(
        &mut self,
        placed: &Placed<'a>,
        r: usize,
        first: &Row,
        columns: &[i64],
        below: &Below<'a>,
    ) -> Result<(), Error> {
        let Placed { row, cells, edges, joins } = placed;
        let column = |edge: i64| columns.binary_search(&edge).unwrap_or(0);
        let mut props = String::new();
        let last = edges[edges.len() - 1];
        let (before, after) = (column(edges[0]), columns.len() - 1 - column(last));
        if before > 0 {
            put!(props, "<w:gridBefore w:val=\"{before}\"/>");
        }
        if after > 0 {
            put!(props, "<w:gridAfter w:val=\"{after}\"/>");
        }
        if before > 0 {
            put!(props, "<w:wBefore w:w=\"{}\" w:type=\"dxa\"/>", edges[0] - columns[0]);
        }
        if after > 0 {
            put!(props, "<w:wAfter w:w=\"{}\" w:type=\"dxa\"/>", columns[columns.len() - 1] - last);
        }
        if row.keep_together {
            props.push_str("<w:cantSplit/>");
        }
        let height = |length: Length| twips(length).max(1);
        match row.height {
            RowHeight::Auto => {}
            RowHeight::AtLeast(high) => {
                put!(props, "<w:trHeight w:val=\"{}\" w:hRule=\"atLeast\"/>", height(high));
            }
            RowHeight::Exactly(high) => {
                put!(props, "<w:trHeight w:val=\"{}\" w:hRule=\"exact\"/>", height(high));
            }
        }
        if row.heading {
            props.push_str("<w:tblHeader/>");
        }
        if of_row(row) != of_row(first) {
            put!(props, "<w:jc w:val=\"{}\"/>", alignment(of_row(row)));
        }
        self.part.text.push_str("<w:tr>");
        if !props.is_empty() {
            put!(self.part.text, "<w:trPr>{props}</w:trPr>");
        }
        for (c, cell) in cells.iter().enumerate() {
            let (from, to) = (edges[c], edges[c + 1]);
            let mut props = format!("<w:tcW w:w=\"{}\" w:type=\"dxa\"/>", to - from);
            let span = column(to) - column(from);
            if span > 1 {
                put!(props, "<w:gridSpan w:val=\"{span}\"/>");
            }
            match joins[c] {
                CellJoin::None => {}
                CellJoin::First => props.push_str("<w:vMerge w:val=\"restart\"/>"),
                CellJoin::WithAbove => props.push_str("<w:vMerge/>"),
            }
            let borders = &cell.borders;
            let mut lines = String::new();
            for (name, side) in [
                ("top", borders.top),
                ("left", borders.left),
                ("bottom", borders.bottom),
                ("right", borders.right),
            ] {
                if let Some(line) = side {
                    border(&mut lines, name, line, 0, What::Table, &mut self.lost);
                }
            }
            if !lines.is_empty() {
                put!(props, "<w:tcBorders>{lines}</w:tcBorders>");
            }
            if cell.fill != Color::Auto {
                shade(&mut props, cell.fill, What::Table, &mut self.lost);
            }
            if around(row) != around(first) {
                put!(props, "<w:tcMar>{}</w:tcMar>", margins(row));
            }
            match cell.align {
                VerticalAlign::Top => {}
                VerticalAlign::Middle => props.push_str("<w:vAlign w:val=\"center\"/>"),
                VerticalAlign::Bottom => props.push_str("<w:vAlign w:val=\"bottom\"/>"),
            }
            self.tell();
            put!(self.part.text, "<w:tc><w:tcPr>{props}</w:tcPr>");
            let blocks = blocks_of(placed, (r, c), below);
            self.blocks(&blocks, None)?;
            self.part.text.push_str("</w:tc>");
        }
        self.part.text.push_str("</w:tr>");
        Ok(())
    }
}

fn of_row(row: &Row) -> Alignment {
    if row.alignment == Alignment::Justify { Alignment::Left } else { row.alignment }
}

/// The room above, at the left of, below and at the right of the text in the cells of a row.
fn around(row: &Row) -> [i64; 4] {
    let Sides { top, right, bottom, left } = row.padding;
    [top, left, bottom, right].map(room)
}

/// The elements that say it.
fn margins(row: &Row) -> String {
    let names = ["top", "left", "bottom", "right"];
    names.iter().zip(around(row)).map(|(name, n)| format!("<w:{name} w:w=\"{n}\" w:type=\"dxa\"/>")).collect()
}
