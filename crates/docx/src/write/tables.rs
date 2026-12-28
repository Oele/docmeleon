//! Tables. Word has the columns of the whole table, and says of each cell how many of them it goes over; in the document each row
//! stands by itself.

use std::collections::HashMap;

use docmeleon_core::{Color, Error, How, Length, What};
use docmeleon_text::{Alignment, Block, Cell, CellJoin, Row, RowHeight, Sides, Table, VerticalAlign};

use super::Writer;
use super::properties::{alignment, border, put, room, shade, twips};

/// A row with the places where its cells begin and end, in twips from the edge of the text.
struct Placed<'a> {
    row: &'a Row,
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
            self.budget.work(row.cells.len())?;
            self.budget.memory(row.cells.len().saturating_mul(4 * size_of::<i64>()))?;
            rows.push(Placed { row, edges: edges(row), joins: Vec::new() });
        }
        let Some(first) = rows.first().map(|placed| placed.row) else {
            return Ok(());
        };
        let below = self.join(&mut rows);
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

    /// Finds which cells go on in the ones below them. Those that are said to be one with a cell that is not above them stand by
    /// themselves. The cells whose text is to stand in another, by the row and the place of that.
    fn join(&mut self, rows: &mut [Placed<'a>]) -> HashMap<(usize, usize), Vec<&'a Cell>> {
        let mut below: HashMap<(usize, usize), Vec<&'a Cell>> = HashMap::new();
        // Of the row above, where each cell's text stands.
        let mut above: Vec<(usize, usize)> = Vec::new();
        for r in 0..rows.len() {
            let (before, rest) = rows.split_at_mut(r);
            let placed = &mut rest[0];
            let mut places = Vec::with_capacity(placed.row.cells.len());
            for (c, cell) in placed.row.cells.iter().enumerate() {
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

    fn row(
        &mut self,
        placed: &Placed<'a>,
        r: usize,
        first: &Row,
        columns: &[i64],
        below: &HashMap<(usize, usize), Vec<&'a Cell>>,
    ) -> Result<(), Error> {
        let Placed { row, edges, joins } = placed;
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
        for (c, cell) in row.cells.iter().enumerate() {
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
            // Word shows nothing of the text of a cell that goes on one above it, so that it stands in that.
            let is_moved = joins[c] == CellJoin::WithAbove && cell.blocks.iter().any(shows);
            let own = cell.blocks.iter().filter(|_| !is_moved);
            let more = below.get(&(r, c)).into_iter().flatten().flat_map(|cell| &cell.blocks);
            let blocks: Vec<&'a Block> = own.chain(more).collect();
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

/// Where the cells of a row begin and end. None is narrower than a twip.
fn edges(row: &Row) -> Vec<i64> {
    let mut at = row.left;
    let mut edges = vec![twips(at)];
    for cell in &row.cells {
        at = at + cell.width;
        let last = edges[edges.len() - 1];
        edges.push(twips(at).max(last + 1));
    }
    edges
}

/// Whether a block shows anything.
fn shows(block: &Block) -> bool {
    match block {
        Block::Paragraph(p) => !p.is_empty(),
        Block::Table(_) => true,
    }
}
