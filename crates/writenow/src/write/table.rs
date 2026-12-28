//! Tables: each cell gets its place in the table.

use docmeleon_core::Color as Shade;
use docmeleon_text::{
    Alignment as Along, Border, BorderKind, Cell, CellJoin, Row, RowHeight, Sides, Table, VerticalAlign,
};

use super::shapes::{LINE, PADDING};
use super::*;
use crate::items::{self, Alignment, Tab, TabKind};

/// The lines of a cell: their numbers in a file.
const PLAIN: u8 = 1;
const THICK: u8 = 3;
const DOUBLE: u8 = 5;
const DOTTED: u8 = 0x11;
const HAIRLINE: u8 = 0xe1;

/// More than text needs that a row is high: 3 points above and below, less the line that it has with the next one.
const AROUND: i64 = 5;
/// So high can a row be.
const MOST_ROW: i64 = 15_000;
/// A cell is not less wide than this.
const LEAST_WIDE: i64 = 7;

/// A cell, with those that are one with it.
struct Place<'a> {
    cell: &'a Cell,
    more: Vec<&'a Cell>,
    /// The first and the last of its rows.
    rows: [usize; 2],
    left: i64,
    right: i64,
    padding: Length,
    /// Along its top, right, bottom and left.
    lines: [u8; 4],
}

impl<'a> Writer<'a> {
    pub(super) fn table(&mut self, table: &'a Table) -> Result<(), Error> {
        // A row without cells is nothing.
        self.budget.memory(table.rows.len() * (size_of::<&Row>() + 32))?;
        let table: Vec<&Row> = table.rows.iter().filter(|row| !row.cells.is_empty()).collect();
        let Some(first) = table.first() else { return Ok(()) };
        if self.is_page_first(first) && !self.out.texts.is_empty() && self.out.kind == Kind::Main {
            self.out.start = Start::Page;
        }
        if self.is_old {
            return self.as_lines(&table);
        }
        let left = table.iter().map(|row| row.left).min().unwrap_or_default();
        let alignment = match first.alignment {
            Along::Center => Alignment::Center,
            Along::Right => Alignment::Right,
            Along::Left | Along::Justify => Alignment::Left,
        };
        let fits = |row: &&Row| {
            let Sides { top, right, bottom, left } = row.padding;
            left == right && points(left) >= points(PADDING) && top.max(bottom) <= Length::ZERO
        };
        if !table.iter().all(fits) {
            self.lose(What::Table, How::Approximated);
        }
        let (mut cells, rows) = self.places(&table, left)?;
        meet(&mut cells, &rows, self.own_page);

        // The text of each cell, and how high the rows are with it.
        let mut heights: Vec<i64> = Vec::with_capacity(table.len());
        for row in &table {
            heights.push(match row.height {
                RowHeight::Auto => 0,
                RowHeight::AtLeast(height) => points(height).clamp(0, MOST_ROW),
                RowHeight::Exactly(height) => {
                    self.lose(What::Table, How::Approximated);
                    points(height).clamp(0, MOST_ROW)
                }
            });
        }
        let mut texts = Vec::with_capacity(cells.len());
        for cell in &cells {
            let (items, needs) = self.cell(cell)?;
            texts.push(items);
            let [from, to] = cell.rows;
            let has: i64 = heights[from..=to].iter().sum();
            let around = if self.own_page && has > 0 { 0 } else { AROUND };
            self.budget.work(to - from + 1)?;
            // The last of its rows gets what is missing.
            heights[to] = (heights[to] + (needs + around - has).max(0)).min(MOST_ROW);
        }

        // WriteNow's tables are on one page, with the line after them. So one that is higher is parted, where no cell is over
        // the place.
        let most = self.page - high(&self.body.1, self.body.0.size);
        let mut is_free = vec![true; table.len()];
        for cell in &cells {
            is_free[cell.rows[0] + 1..=cell.rows[1]].fill(false);
        }
        // The first part goes where there is still room on the page, if a row fits there.
        let all: i64 = heights.iter().sum();
        let rest = if self.out.start == Start::Below { most - self.out.used } else { most };
        let mut down = 0;
        let fits = (1..table.len()).find(|&r| {
            down += heights[r - 1];
            is_free[r]
        });
        let mut limit = if all > most && fits.is_some() && down <= rest { rest } else { most };
        let mut parts = vec![0];
        let (mut high, mut since, mut last_free) = (0, 0, 0);
        for (r, height) in heights.iter().enumerate() {
            if r > since && is_free[r] {
                last_free = r;
            }
            high += height;
            if self.out.kind == Kind::Main && high > limit && last_free > since {
                limit = most;
                parts.push(last_free);
                since = last_free;
                high = heights[since..=r].iter().sum();
            }
        }
        if parts.len() > 1 {
            self.lose(What::Table, How::Approximated);
        }
        parts.push(table.len());
        let ruler = Ruler {
            style: self.out.style,
            left: points(self.frame.left + left).clamp(0, 16_000) as i16,
            first: points(self.frame.left + left).clamp(0, 16_000) as i16,
            right: points(self.frame.right).clamp(0, 16_000) as i16,
            spacing: 16,
            alignment,
            ..Ruler::default()
        };
        let mut all = cells.iter().zip(texts).peekable();
        for part in parts.windows(2) {
            let &[from, to] = part else { continue };
            let mut own = Vec::new();
            while let Some(cell) = all.next_if(|(cell, _)| cell.rows[0] < to) {
                own.push(cell);
            }
            self.part(own, &ruler, &heights[from..to], from)?;
        }
        Ok(())
    }

    /// Whether the first paragraph of a table is to start a page.
    fn is_page_first(&self, row: &Row) -> bool {
        let first = row.cells.first().and_then(|cell| cell.blocks.first());
        matches!(first, Some(Block::Paragraph(p)) if p.props.page_break_before == Some(true))
    }

    /// The cells with their places across, in the order of the file, and for each row which cells are in it from the left.
    fn places(
        &mut self,
        table: &[&'a Row],
        left: Length,
    ) -> Result<(Vec<Place<'a>>, Vec<Vec<usize>>), Error> {
        let mut cells: Vec<Place<'a>> = Vec::new();
        let mut rows: Vec<Vec<usize>> = Vec::new();
        for (r, row) in table.iter().enumerate() {
            self.budget.work(row.cells.len() + 1)?;
            self.budget.memory(row.cells.len() * (size_of::<Place<'_>>() + 8) + size_of::<Vec<usize>>())?;
            if row.heading {
                self.lose(What::Table, How::Approximated);
            }
            let above = rows.last().map_or(&[][..], |row| &row[..]);
            let mut above = above.iter().peekable();
            let mut here = Vec::with_capacity(row.cells.len());
            let mut at = row.left - left;
            let mut end = i64::MIN;
            for cell in &row.cells {
                let from = points(at).clamp(0, 15_000).max(end);
                at = at + cell.width;
                let to = points(at).clamp(0, 15_000).max(from + LEAST_WIDE);
                if self.own_page && is_gap(cell) {
                    end = points(at).clamp(0, 15_000).max(from);
                    continue;
                }
                // One with that above it, if there is one of the same width at the same place.
                if cell.join == CellJoin::WithAbove {
                    let is_near = |a: i64, b: i64| (a - b).abs() <= 1;
                    while above.next_if(|&&i| cells[i].left < from - 1).is_some() {}
                    let upper = above.peek().map(|&&i| i);
                    if let Some(i) =
                        upper.filter(|&i| is_near(cells[i].left, from) && is_near(cells[i].right, to))
                    {
                        cells[i].rows[1] = r;
                        cells[i].more.push(cell);
                        here.push(i);
                        end = cells[i].right;
                        continue;
                    }
                }
                end = to;
                self.count_cell(cell);
                here.push(cells.len());
                let lines =
                    [&cell.borders.top, &cell.borders.right, &cell.borders.bottom, &cell.borders.left];
                cells.push(Place {
                    cell,
                    more: Vec::new(),
                    rows: [r, r],
                    left: from,
                    right: to,
                    padding: row.padding.left,
                    lines: lines.map(line_of),
                });
            }
            rows.push(here);
        }
        // The line below is that of the last of its rows.
        for cell in &mut cells {
            if let Some(last) = cell.more.last() {
                cell.lines[2] = line_of(&last.borders.bottom);
            }
        }
        Ok((cells, rows))
    }

    fn count_cell(&mut self, cell: &Cell) {
        let Cell { align, borders, .. } = cell;
        let all = [&borders.top, &borders.right, &borders.bottom, &borders.left];
        let is_colored = all.into_iter().flatten().any(|line| match line.color {
            Shade::Auto => false,
            Shade::Rgb(rgb) => rgb != Rgb::BLACK,
        });
        if *align != VerticalAlign::Top || is_colored {
            self.lose(What::Table, How::Approximated);
        }
    }

    /// The text of a cell, and how high it is.
    fn cell(&mut self, place: &Place<'a>) -> Result<(Vec<Item>, i64), Error> {
        let extra = place.padding - PADDING;
        let frame = Frame { left: extra, right: LINE + extra, width: place.right - place.left + 1 };
        let frame = std::mem::replace(&mut self.frame, frame);
        // What WriteNow said of its own tables is not made more by an estimate.
        let own = Out { in_cell: true, is_tight: self.own_page, ..Out::new(self.out.kind, self.out.style) };
        let out = std::mem::replace(&mut self.out, own);
        let after = std::mem::take(&mut self.after);
        self.blocks(&place.cell.blocks)?;
        for more in &place.more {
            // Only a damaged document has words there.
            if more.blocks.iter().any(|block| !matches!(block, Block::Paragraph(p) if p.is_empty())) {
                self.blocks(&more.blocks)?;
            }
        }
        if self.out.texts.is_empty() {
            let (look, _) = self.body.clone();
            let (ruler, _) = self.ruler_of(&ParaProps::default(), 0, look.size, self.frame);
            let look = Look { para_style: TABLE, ..look };
            self.line(Vec::new(), &Ruler { style: TABLE, ..ruler }, &[], look, Space::default())?;
        }
        self.after = after;
        self.frame = frame;
        let text = std::mem::replace(&mut self.out, out).joined();
        Ok((text.items, text.height.min(15_000).into()))
    }

    /// Writes the cells of some rows, from this one on, as a table.
    fn part(
        &mut self,
        cells: Vec<(&Place<'a>, Vec<Item>)>,
        ruler: &Ruler,
        heights: &[i64],
        from: usize,
    ) -> Result<(), Error> {
        self.end_table()?;
        if self.out.kind == Kind::Main {
            if self.starts_page() && !self.starts_section {
                self.next_page();
            }
            self.starts_section = false;
            // With what is kept with it, it is in one text.
            if self.out.start != Start::Below || self.out.is_fresh || !self.out.keep {
                self.budget.memory(size_of::<Text>())?;
                let start = std::mem::take(&mut self.out.start);
                self.end_text();
                self.out.texts.push(Text { start, keep: true, ..Text::default() });
                (self.out.is_fresh, self.out.is_asked) = (false, self.out.keep);
            }
        }
        let mut tops = vec![0];
        for height in heights {
            tops.push(tops[tops.len() - 1] + height.max(&2));
        }
        let place = |n: i64| n.clamp(0, 32_000) as i16;
        let high = tops[tops.len() - 1];
        // Some cell is at the left edge of each table.
        let edge = cells.iter().map(|cell| cell.0.left).min().unwrap_or(0);
        let wide = cells.iter().map(|cell| cell.0.right).max().unwrap_or(0) - edge;
        let left = (i64::from(ruler.left) + edge).min(16_000) as i16;
        self.out.ruler(&Ruler { left, first: left, ..ruler.clone() });
        let whole = [0, 0, place(high + 1), place(wide + 1)];
        self.out.item(Item::Table(items::Cell { fill: WHITE, place: whole, ..items::Cell::default() }));
        for (cell, items) in cells {
            let [first, last] = cell.rows.map(|row| row - from);
            let fill = self.fill(cell.cell.fill);
            self.out.item(Item::Cell(items::Cell {
                state: 0,
                fill,
                lines: cell.lines,
                place: [
                    place(tops[first]),
                    place(cell.left - edge),
                    place(tops[last + 1] + 1),
                    place(cell.right - edge + 1),
                ],
            }));
            let mut items = items.into_iter();
            if self.out.kind == Kind::Main && !self.marks.is_empty() {
                // Headers and footers are brought in after the two records that a cell starts with.
                for item in items.by_ref().take(2) {
                    if let Item::Look(look) = item {
                        self.out.look = Some(look);
                    }
                    self.out.item(item);
                }
                let look = self.out.look.unwrap_or(self.body.0);
                self.put_marks(look)?;
            }
            items.for_each(|item| self.out.item(item));
        }
        self.out.item(Item::EndTable);
        self.out.higher(high + 1);
        (self.out.look, self.out.ruler, self.out.after_table) = (None, None, true);
        Ok(())
    }

    /// Writes a table that is in a cell. WriteNow has none there: each row is a paragraph, with tabs where its cells begin.
    pub(super) fn nested(&mut self, table: &'a Table) -> Result<(), Error> {
        let rows: Vec<&Row> = table.rows.iter().collect();
        self.as_lines(&rows)
    }

    fn as_lines(&mut self, rows: &[&'a Row]) -> Result<(), Error> {
        self.lose(What::Table, How::Approximated);
        for row in rows {
            self.budget.work(row.cells.len() + 1)?;
            let (look, _) = self.body.clone();
            let look = Look { para_style: TABLE, ..look };
            let mut pieces = Vec::new();
            self.row(row, look, &mut pieces)?;
            let mark = pieces.iter().rev().find_map(Piece::look).unwrap_or(look);
            let (mut ruler, _) = self.ruler_of(&ParaProps::default(), 0, look.size, self.frame);
            ruler.style = TABLE;
            let mut at = row.left.max(Length::ZERO);
            let mut end = 0;
            for cell in &row.cells {
                at = at + cell.width;
                let position = points(self.frame.left.max(Length::ZERO) + at).clamp(0, 16_000);
                if position > end {
                    ruler.tabs.push(Tab { position: position as u16, kind: TabKind::Left });
                    end = position;
                }
            }
            ruler.tabs.truncate(60);
            self.pieces(pieces, ruler, &[], mark, Space::default())?;
            self.paragraph += 1;
            for blocks in std::mem::take(&mut self.after) {
                self.blocks(blocks)?;
            }
        }
        Ok(())
    }

    fn row(&mut self, row: &'a Row, plain: Look, out: &mut Vec<Piece>) -> Result<(), Error> {
        self.enter()?;
        for (n, cell) in row.cells.iter().enumerate() {
            let look = out.iter().rev().find_map(Piece::look).unwrap_or(plain);
            if n > 0 {
                out.push(Piece::Tab(look));
            }
            for (i, block) in cell.blocks.iter().enumerate() {
                self.budget.work(1)?;
                if i > 0 {
                    out.push(Piece::Letters(b" ".to_vec(), look));
                }
                match block {
                    Block::Paragraph(p) => {
                        self.inlines(p.typed_label(), p.style, TABLE, out)?;
                        self.inlines(&p.inlines, p.style, TABLE, out)?;
                    }
                    Block::Table(table) => {
                        for row in &table.rows {
                            self.row(row, plain, out)?;
                        }
                    }
                }
            }
        }
        self.depth -= 1;
        Ok(())
    }
}

/// Whether there is nothing in a cell, not even a style: so we read a place in a table of WriteNow where it has no cell.
fn is_gap(cell: &Cell) -> bool {
    // These are said of the whole table.
    let nothing = |p: &Paragraph| {
        let ParaProps { page_break_before, keep_together, keep_with_next, .. } = p.props;
        let props = ParaProps { page_break_before, keep_together, keep_with_next, ..ParaProps::default() };
        *p == Paragraph { props, ..Paragraph::default() }
    };
    let is_plain = matches!(&cell.blocks[..], [Block::Paragraph(p)] if nothing(p));
    is_plain && cell.join == CellJoin::None && cell.borders == Sides::default() && cell.fill == Shade::Auto
}

fn line_of(border: &Option<Border>) -> u8 {
    let Some(border) = border else { return 0 };
    let quarters = border.width.in_units(Unit::QUARTER_POINT);
    match border.kind {
        BorderKind::Double => DOUBLE,
        BorderKind::Dotted | BorderKind::Dashed => DOTTED,
        _ if quarters < 2 => HAIRLINE,
        _ if quarters <= 6 => PLAIN,
        _ => THICK,
    }
}

/// What two cells have of the line between them, each a line and from where to where it is along that. WriteNow's own say
/// themselves what each has.
fn between(a: (u8, [i64; 2]), b: (u8, [i64; 2]), is_own: bool) -> [u8; 2] {
    // A line of one of them, if that is as long, says what the other has: what is on the edge itself.
    let shared = |(line, [from, to]): (u8, [i64; 2]), other: [i64; 2]| {
        if !is_own && from <= other[0] && other[1] <= to { line & 0x31 } else { 0 }
    };
    match (a.0, b.0) {
        (0, line) => [shared(b, a.1), line],
        (line, 0) => [line, shared(a, b.1)],
        // Set for both, each has a half of a double line.
        (DOUBLE, DOUBLE) => [0x82; 2],
        (THICK, THICK) => [0x83; 2],
        (HAIRLINE, HAIRLINE) => [0xa1; 2],
        lines => [lines.0, lines.1],
    }
}

/// Gives cells beside each other what each has of the line between them.
fn meet(cells: &mut [Place<'_>], rows: &[Vec<usize>], is_own: bool) {
    const TOP: usize = 0;
    const RIGHT: usize = 1;
    const BOTTOM: usize = 2;
    const LEFT: usize = 3;
    let own: Vec<[u8; 4]> = cells.iter().map(|cell| cell.lines).collect();
    for row in rows {
        for pair in row.windows(2) {
            let &[a, b] = pair else { continue };
            if cells[a].right == cells[b].left {
                let down = |i: usize, side: usize| (own[i][side], cells[i].rows.map(|row| row as i64));
                let lines = between(down(a, RIGHT), down(b, LEFT), is_own);
                [cells[a].lines[RIGHT], cells[b].lines[LEFT]] = lines;
            }
        }
    }
    for pair in rows.windows(2) {
        let [upper, lower] = pair else { continue };
        let mut from = 0;
        for &a in upper {
            while lower.get(from).is_some_and(|&b| cells[b].right <= cells[a].left) {
                from += 1;
            }
            for &b in &lower[from..] {
                if cells[b].left >= cells[a].right {
                    break;
                }
                if a != b {
                    let across = |i: usize, side: usize| (own[i][side], [cells[i].left, cells[i].right]);
                    let lines = between(across(a, BOTTOM), across(b, TOP), is_own);
                    // Another cell can have given it a line already.
                    if own[a][BOTTOM] > 0 || lines[0] > 0 {
                        cells[a].lines[BOTTOM] = lines[0];
                    }
                    if own[b][TOP] > 0 || lines[1] > 0 {
                        cells[b].lines[TOP] = lines[1];
                    }
                }
            }
        }
    }
}
