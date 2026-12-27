//! Tables. In a document each row has cells as wide as they like; in a file a table has columns, and a cell goes over some of them.

use std::collections::HashMap;

use docmeleon_core::{Color, Error, How, Length, What};
use docmeleon_text::{Alignment, Block, Cell, CellJoin, Row, RowHeight, Table, VerticalAlign};

use super::Writer;
use super::props::{borders, color_text};
use super::sheet::{Kind, style_for};
use super::story::Flow;
use super::tags::Tags;
use crate::units::length_text;

/// A column has a width.
const LEAST_WIDTH: Length = Length::twips(1);

/// The place of a cell: its row in the table, and its place there.
type At = (usize, usize);

/// Which cells are one with others.
#[derive(Default)]
struct Joins {
    /// The first of those that a cell is one with.
    first: HashMap<At, At>,
    /// The others by the first, from above.
    others: HashMap<At, Vec<At>>,
}

/// Where the edges of a row's cells are, from its own left one.
fn edges(row: &Row) -> Vec<Length> {
    let mut at = Length::ZERO;
    let mut edges = vec![at];
    for cell in &row.cells {
        at = at + cell.width.max(LEAST_WIDTH);
        edges.push(at);
    }
    edges
}

impl Writer<'_> {
    pub(super) fn table(&mut self, table: &Table, out: &mut Tags, flow: &mut Flow) -> Result<(), Error> {
        self.enter()?;
        let count: usize = table.rows.iter().map(|row| row.cells.len() + 1).sum();
        self.budget.work(count)?;
        self.budget.memory(count * 100)?;
        let edges: Vec<Vec<Length>> = table.rows.iter().map(edges).collect();
        let joins = self.joins(table, &edges);
        let mut from = 0;
        for end in 1..=table.rows.len() {
            if end < table.rows.len() && self.goes_on(&table.rows, from, end, &edges, &joins) {
                continue;
            }
            self.rows(table, from..end, &edges, &joins, out, flow)?;
            from = end;
        }
        if table.rows.is_empty() {
            self.lose(What::Table, How::Dropped);
        }
        self.leave();
        Ok(())
    }

    /// Which cells are one: those that say so, and have the same edges as the one above.
    fn joins(&mut self, table: &Table, edges: &[Vec<Length>]) -> Joins {
        let mut joins = Joins::default();
        for (r, row) in table.rows.iter().enumerate() {
            let mut k = 0;
            for (c, cell) in row.cells.iter().enumerate().filter(|(_, cell)| cell.join == CellJoin::WithAbove)
            {
                let above = r.checked_sub(1).map(|above| (&table.rows[above], &edges[above]));
                let first = above.and_then(|(above, at)| {
                    let has_same_edge = (above.left, above.alignment) == (row.left, row.alignment);
                    while at.get(k).is_some_and(|edge| *edge < edges[r][c]) {
                        k += 1;
                    }
                    let is_same = has_same_edge && at.get(k..k + 2) == edges[r].get(c..c + 2);
                    match above.cells.get(k).filter(|_| is_same)?.join {
                        CellJoin::None => None,
                        CellJoin::First => Some((r - 1, k)),
                        CellJoin::WithAbove => joins.first.get(&(r - 1, k)).copied(),
                    }
                });
                let Some(first) = first else {
                    // There is nothing that it could be one with.
                    self.lose(What::Table, How::Approximated);
                    continue;
                };
                joins.first.insert((r, c), first);
                joins.others.entry(first).or_default().push((r, c));
                let of = &table.rows[first.0].cells[first.1];
                let is_like = (cell.borders.left, cell.borders.right, cell.fill, cell.align)
                    == (of.borders.left, of.borders.right, of.fill, of.align);
                if !is_like {
                    self.lose(What::Table, How::Approximated);
                }
            }
        }
        joins
    }

    /// Whether a row can be in one table of the file with those before it since `from`.
    fn goes_on(
        &mut self,
        rows: &[Row],
        from: usize,
        at: usize,
        edges: &[Vec<Length>],
        joins: &Joins,
    ) -> bool {
        let (row, before) = (&rows[at], &rows[from..at]);
        let is_joined = (0..row.cells.len()).any(|c| joins.first.contains_key(&(at, c)));
        let is_at_same_place = (row.left, row.alignment) == (before[0].left, before[0].alignment);
        let is_as_wide = edges[at].last() == edges[from].last();
        // A heading belongs to the rows below it. A table has only one.
        let is_below_heading = before.iter().all(|row| row.heading);
        let has_heading = before.iter().any(|row| row.heading);
        let is_second_heading = row.heading && has_heading && !before[before.len() - 1].heading;
        is_joined || (is_at_same_place && (is_as_wide || is_below_heading) && !is_second_heading)
    }

    fn rows(
        &mut self,
        table: &Table,
        which: std::ops::Range<usize>,
        edges: &[Vec<Length>],
        joins: &Joins,
        out: &mut Tags,
        flow: &mut Flow,
    ) -> Result<(), Error> {
        let rows = &table.rows[which.clone()];
        let mut all: Vec<Length> = edges[which.clone()].iter().flatten().copied().collect();
        all.sort();
        all.dedup();
        let width = all.last().copied().unwrap_or_default().max(LEAST_WIDTH);
        self.start_table(&rows[0], width, out, flow)?;
        let mut columns: Vec<(Length, usize)> = Vec::new();
        for pair in all.windows(2) {
            match columns.last_mut() {
                Some((width, count)) if *width == pair[1] - pair[0] => *count += 1,
                _ => columns.push((pair[1] - pair[0], 1)),
            }
        }
        if columns.is_empty() {
            columns.push((width, 1));
        }
        for (width, count) in columns {
            let mut style = style_for("table-column");
            style.start("style:table-column-properties").say_length("style:column-width", width);
            let style = self.auto(Kind::Column, style)?;
            out.start("table:table-column").say("table:style-name", &style);
            repeated(out, "table:number-columns-repeated", count);
            out.end();
        }
        out.line();
        let mut has_heading = false;
        for (r, row) in which.clone().zip(rows) {
            let was = r
                .checked_sub(1)
                .filter(|before| which.contains(before))
                .is_some_and(|before| table.rows[before].heading);
            if row.heading && !was {
                if std::mem::replace(&mut has_heading, true) {
                    self.lose(What::Table, How::Approximated);
                }
                out.start("table:table-header-rows").line();
            }
            self.row(table, r, &edges[r], &all, joins, out, flow)?;
            let goes_on = which.contains(&(r + 1)) && table.rows[r + 1].heading;
            if row.heading && !goes_on {
                out.end().line();
            }
        }
        out.end().line();
        Ok(())
    }

    fn start_table(
        &mut self,
        first: &Row,
        width: Length,
        out: &mut Tags,
        flow: &mut Flow,
    ) -> Result<(), Error> {
        let mut style = style_for("table");
        let turn = flow.turn.take();
        if let Some(master) = turn.as_ref().and_then(|turn| turn.master.as_ref()) {
            style.say("style:master-page-name", master);
        }
        style.start("style:table-properties").say_length("style:width", width);
        style.say(
            "table:align",
            match first.alignment {
                Alignment::Center => "center",
                Alignment::Right => "right",
                _ => "left",
            },
        );
        style.say_length("fo:margin-left", first.left).say("table:border-model", "collapsing");
        if let Some(number) = turn.as_ref().and_then(|turn| turn.number) {
            style.say("style:page-number", &number.to_string());
        }
        // The first paragraph in it cannot start a page by itself.
        let paragraph = first.cells.first().and_then(|cell| cell.blocks.first());
        if let Some(Block::Paragraph(p)) = paragraph
            && self.paras_at(&p.props, p.style).page_break_before == Some(true)
            && turn.is_none()
        {
            style.say("fo:break-before", "page");
        }
        let style = self.auto(Kind::Table, style)?;
        let name = format!("Table_{}", self.id());
        out.start("table:table").say("table:name", &name).say("table:style-name", &style).line();
        Ok(())
    }

    #[expect(clippy::too_many_arguments, reason = "the row, and where it is")]
    fn row(
        &mut self,
        table: &Table,
        r: usize,
        edges: &[Length],
        all: &[Length],
        joins: &Joins,
        out: &mut Tags,
        flow: &mut Flow,
    ) -> Result<(), Error> {
        let row = &table.rows[r];
        out.start("table:table-row");
        let height = match row.height {
            RowHeight::AtLeast(height) if height > Length::ZERO => Some(("style:min-row-height", height)),
            RowHeight::Exactly(height) if height > Length::ZERO => Some(("style:row-height", height)),
            _ => None,
        };
        if height.is_some() || row.keep_together {
            let mut style = style_for("table-row");
            style.start("style:table-row-properties");
            if let Some((name, height)) = height {
                style.say_length(name, height);
            }
            if row.keep_together {
                style.say("fo:keep-together", "always");
            }
            let style = self.auto(Kind::Row, style)?;
            out.say("table:style-name", &style);
        }
        out.line();
        let mut at = 0;
        for (c, cell) in row.cells.iter().enumerate() {
            let columns = all[at..].iter().take_while(|edge| **edge < edges[c + 1]).count();
            at += columns;
            if joins.first.contains_key(&(r, c)) {
                covered(out, columns);
                continue;
            }
            let others = joins.others.get(&(r, c)).map(Vec::as_slice).unwrap_or_default();
            let others: Vec<&Cell> = others.iter().map(|(r, c)| &table.rows[*r].cells[*c]).collect();
            let style = self.cell_style(cell, row, others.last().copied())?;
            out.start("table:table-cell").say("table:style-name", &style);
            repeated(out, "table:number-columns-spanned", columns);
            repeated(out, "table:number-rows-spanned", others.len() + 1);
            out.say("office:value-type", "string").line();
            let has_pages = std::mem::replace(&mut flow.has_pages, false);
            self.blocks(&cell.blocks, out, flow)?;
            for other in others.iter().filter(|other| has_text(&other.blocks)) {
                self.blocks(&other.blocks, out, flow)?;
            }
            flow.has_pages = has_pages;
            out.end().line();
            covered(out, columns - 1);
        }
        // Where the other rows go on there is a cell without lines, as LibreOffice makes one itself.
        let rest = all.len() - 1 - at.min(all.len() - 1);
        if rest > 0 || row.cells.is_empty() {
            self.lose(What::Table, How::Approximated);
            let style = self.cell_style(&Cell::default(), row, None)?;
            out.start("table:table-cell").say("table:style-name", &style);
            repeated(out, "table:number-columns-spanned", rest.max(1));
            out.start("text:p").end().end();
            covered(out, rest.max(1) - 1);
        }
        out.end().line();
        Ok(())
    }

    /// The style of a cell, of which the lowest part is `last` if it goes over more rows than one.
    fn cell_style(&mut self, cell: &Cell, row: &Row, last: Option<&Cell>) -> Result<std::rc::Rc<str>, Error> {
        let mut style = style_for("table-cell");
        style.start("style:table-cell-properties");
        let mut sides = cell.borders;
        sides.bottom = last.unwrap_or(cell).borders.bottom;
        borders(&mut style, &sides);
        let room = row.padding.max(Length::ZERO);
        style.say("fo:padding-top", "0pt").say("fo:padding-bottom", "0pt");
        style.say("fo:padding-left", &length_text(room)).say("fo:padding-right", &length_text(room));
        if cell.fill != Color::Auto {
            style.say("fo:background-color", &color_text(cell.fill, "transparent"));
        }
        style.say(
            "style:vertical-align",
            match cell.align {
                VerticalAlign::Top => "top",
                VerticalAlign::Middle => "middle",
                VerticalAlign::Bottom => "bottom",
            },
        );
        self.auto(Kind::Cell, style)
    }
}

/// Says how many there are, if that is more than one.
fn repeated(out: &mut Tags, name: &str, count: usize) {
    if count > 1 {
        out.say(name, &count.to_string());
    }
}

/// The places of cells that another one goes over.
fn covered(out: &mut Tags, count: usize) {
    if count > 0 {
        out.start("table:covered-table-cell");
        repeated(out, "table:number-columns-repeated", count);
        out.end();
    }
}

/// Whether there is more than empty paragraphs.
pub(crate) fn has_text(blocks: &[Block]) -> bool {
    blocks.iter().any(|block| match block {
        Block::Paragraph(p) => !p.is_empty(),
        Block::Table(_) => true,
    })
}
