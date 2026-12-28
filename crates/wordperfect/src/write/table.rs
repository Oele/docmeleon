//! Tables, whose cells all stand between the same edges.

use super::*;
use crate::grid::{Grid, Place, is_empty};

/// So many columns WordPerfect has at most.
const MOST_COLUMNS: usize = 32;

/// The numbers of the lines around cells, from the least to be seen to the most.
const SINGLE: u16 = 1;
const DOUBLE: u16 = 2;
const DASHED: u16 = 3;
const DOTTED: u16 = 4;
const THICK: u16 = 5;
const EXTRA_THICK: u16 = 6;
/// The cell has a shade.
const SHADE: u16 = 0x4000;
/// The word says how often the next one holds.
const COUNT: u16 = 0x8000;

/// The lines around a cell in one column of a row: above, left, below, right.
type Lines = [u16; 4];

impl<'a> Writer<'a> {
    pub(super) fn table(&mut self, table: &'a Table) -> Result<(), Error> {
        self.budget.memory(table.rows.len() * size_of::<&Row>())?;
        // A row without cells is nothing.
        let rows: Vec<&Row> = table.rows.iter().filter(|row| !row.cells.is_empty()).collect();
        let Some(first) = rows.first() else { return Ok(()) };
        if self.out.in_cell {
            return self.as_text(&rows);
        }
        if self.out.kind != Kind::Box && !(self.out.is_main() && !self.out.has_columns) {
            // WordPerfect has tables only in the text itself and in boxes.
            return self.in_box(table, &rows);
        }
        let first_block = first.cells.first().and_then(|cell| cell.blocks.first());
        if self.out.is_main()
            && matches!(first_block, Some(Block::Paragraph(p)) if p.props.page_break_before == Some(true))
            && !(self.out.end == Some(End::Page) || self.out.end.is_none() && self.out.is_fresh)
        {
            self.out.end_with(End::Page);
        }
        self.start_block();
        self.out.attributes_off(0);
        self.start_kept();
        self.write_table(&rows)
    }

    /// The text of a table in a cell.
    fn as_text(&mut self, rows: &[&'a Row]) -> Result<(), Error> {
        self.lose(What::Table, How::Replaced);
        for cell in rows.iter().flat_map(|row| &row.cells) {
            if cell.join != CellJoin::WithAbove || !is_empty(cell) {
                self.blocks(&cell.blocks)?;
            }
        }
        Ok(())
    }

    /// A table in a box that stands in a line of its own.
    fn in_box(&mut self, table: &'a Table, rows: &[&'a Row]) -> Result<(), Error> {
        let around = self.out.frame;
        let (width, left) = (around.width(), self.first.margins[0]);
        // Nothing is further left than the box, so a box with a table that hangs out does so itself.
        let is_left = rows.iter().all(|row| row.alignment == Alignment::Left) && !around.is_fixed;
        let out = rows.iter().map(|row| units(row.left)).min().filter(|_| is_left).unwrap_or(0);
        let out = out.clamp(-around.edges[0], 0);
        let frame = Frame { edges: [left - out, left - out + width], is_fixed: true };
        let (written, count) = (self.written_notes.clone(), self.after.len());
        let (text, height) = self.apart(Kind::Box, frame, |writer| writer.table(table))?;
        let Some(code) = self.a_box([width, height], 16, 0, &text) else {
            // Its notes are still to be written.
            self.written_notes = written;
            self.after.truncate(count);
            return self.as_text(rows);
        };
        self.start_block();
        self.start_kept();
        let Frame { edges, is_fixed } = around;
        let margins = if is_fixed { self.first_margins() } else { [edges[0] + out, self.paper - edges[1]] };
        self.out.stand(Held { margins, spacing: 256, height: 0, leading: 0, ..self.out.now.clone() });
        self.budget.memory(code.len())?;
        self.out.text.extend(code);
        self.out.end = Some(End::Line);
        self.out.height = self.out.height.saturating_add(height);
        if self.out.kind == Kind::Main {
            for blocks in std::mem::take(&mut self.after) {
                self.blocks(blocks)?;
            }
        }
        Ok(())
    }

    fn write_table(&mut self, rows: &[&'a Row]) -> Result<(), Error> {
        let frame = self.out.frame;
        let Grid { edges, places, lost } = Grid::new(rows, MOST_COLUMNS, &mut self.budget)?;
        for _ in 0..lost {
            self.lose(What::Table, How::Approximated);
        }
        let columns = edges.len() - 1;
        let first = rows[0];
        // Where it stands: at the left edge, right, in the middle, or at a place of its own.
        let place: u8 = match first.alignment {
            Alignment::Right => 1,
            Alignment::Center => 2,
            _ if edges[0] == 0 => 0,
            _ => 4,
        };
        let width = edges[columns] - edges[0];
        let left = match place {
            1 => frame.edges[1] - width,
            2 => (frame.edges[0] + frame.edges[1] - width) / 2,
            _ => frame.edges[0] + edges[0],
        }
        .max(0);
        let padding = room_in(first);
        let headings = rows.iter().take_while(|row| row.heading).count();
        let is_other = |row: &&&Row| room_in(row) != padding || row.alignment != first.alignment;
        let others =
            rows.iter().filter(is_other).count() + rows[headings..].iter().filter(|row| row.heading).count();
        for _ in 0..others {
            self.lose(What::Table, How::Approximated);
        }
        let shade = self.shade(rows);

        let mut data = vec![0; 24];
        // As many columns before as now, all the same.
        data[2..4].copy_from_slice(&(columns as u16).to_le_bytes());
        data.resize(24 + 5 * columns, 0);
        data.extend([place, shade.unwrap_or(10)]);
        let Sides { top, right, bottom, left: before } = padding.map(held::word);
        let words = [
            columns as u16,
            self.next_number(3),
            held::word(left),
            before,
            right,
            top,
            bottom,
            headings as u16,
            0,
            0,
            held::word(left),
        ];
        data.extend(words.into_iter().flat_map(u16::to_le_bytes));
        data.extend(edges.windows(2).flat_map(|pair| held::word(pair[1] - pair[0]).to_le_bytes()));
        // Of each column the attributes and where its text stands; each cell says it of itself.
        data.extend(vec![0; 3 * columns + 2]);
        self.out.put(&Code::Group(0xd2, 11, &data));

        self.budget.memory(rows.len().saturating_mul(columns) * size_of::<Lines>())?;
        let lines = lines(&places, columns);
        let around = self.out.now.clone();
        self.out.in_cell = true;
        let mut before = (3, 0, vec![COUNT | columns as u16, SINGLE | SINGLE << 3]);
        for (r, (row, places)) in rows.iter().zip(&places).enumerate() {
            let (flags, height) = match row.height {
                RowHeight::Auto => (3, 0),
                RowHeight::AtLeast(height) => {
                    if height > Length::ZERO {
                        self.lose(What::Table, How::Approximated);
                    }
                    (3, 0)
                }
                // More than a line, but only as high as this.
                RowHeight::Exactly(height) => (1, held::word(units(height).max(1))),
            };
            let shades = places.iter().flat_map(|place| {
                let has = place.cell.is_some_and(|cell| grey(cell.fill).is_some());
                std::iter::repeat_n(if has && shade.is_some() { SHADE } else { 0 }, place.span)
            });
            let words = lines[r].iter().zip(shades);
            let words = words.map(|([top, left, bottom, right], shade)| {
                top | left << 3 | bottom << 8 | right << 11 | shade
            });
            let now = (flags, height, in_short(words));
            let data = [&of_row(&before)[..], &of_row(&now), &[0; 2]].concat();
            self.out.put(&Code::Group(0xdc, 1, &data));
            before = now;
            // A row is as high as the highest of its cells, and one with nothing in it has a line.
            let start = self.out.height;
            let mut highest = around.line();
            for place in places {
                self.out.height = start;
                // The last row is with the one above it, whatever comes after it.
                let is_kept = if r + 1 == rows.len() {
                    self.out.goes_on || self.out.is_held
                } else {
                    place.cell.or(row.cells.first()).is_some_and(|cell| self.is_kept(cell))
                };
                self.cell(place, is_kept, left, &edges, padding, &around)?;
                highest = highest.max(self.out.height - start);
            }
            let own = if height > 0 { height.into() } else { highest + padding.top + padding.bottom };
            self.out.height = start.saturating_add(own);
        }
        let mut data = of_row(&before);
        data.extend(((rows.len() - 1).min(0xffff) as u16).to_le_bytes());
        data.extend([0, 0, 0, 0, columns as u8]);
        self.out.put(&Code::Group(0xdc, 2, &data));
        self.out.in_cell = false;
        self.out.frame = frame;
        self.out.end = None;
        self.out.now.alignment = around.alignment;
        // Each cell took over what held around the table, or did not.
        self.out.also = Some(around);
        Ok(())
    }

    fn cell(
        &mut self,
        place: &Place<'a>,
        is_kept: bool,
        left: i32,
        edges: &[i32],
        padding: Sides<i32>,
        around: &Held,
    ) -> Result<(), Error> {
        let (mut flags, mut alignment) = (1, 0);
        let (mut blocks, mut more): (&[Block], &[&Cell]) = (&[], &[]);
        if let Some(cell) = place.cell.filter(|_| !place.is_below) {
            flags |= match cell.align {
                VerticalAlign::Top => 0,
                VerticalAlign::Bottom => 1 << 2,
                VerticalAlign::Middle => 2 << 2,
            };
            (blocks, more) = (&cell.blocks, &place.more);
            if let Some(Block::Paragraph(p)) = cell.blocks.first() {
                alignment = self.alignment_of(p);
            }
        }
        let span = place.span as u8 | if place.is_below { 0x80 } else { 0 };
        let rows = place.rows.min(255) as u8;
        self.out.put(&Code::Group(
            0xdc,
            0,
            &[flags, place.from as u8, span, rows, 0, 0, 0, 0, 0, 0, alignment],
        ));
        if self.out.kind == Kind::Main && is_kept != self.out.is_held {
            self.out.put(&Code::Fixed(0xc5, &[u8::from(!is_kept), 0, 0]));
            self.out.is_held = is_kept;
        }
        let start = left + edges[place.from] - edges[0] + padding.left;
        let end = left + edges[place.from + place.span] - edges[0] - padding.right;
        self.out.frame = Frame { edges: [start, end.max(start + 1)], is_fixed: true };
        self.out.end = None;
        self.out.also = Some(Held { alignment, ..around.clone() });
        self.out.now.alignment = alignment;
        self.blocks(blocks)?;
        for cell in more.iter().filter(|cell| !is_empty(cell)) {
            self.blocks(&cell.blocks)?;
        }
        self.out.attributes_off(0);
        self.out.end = None;
        Ok(())
    }

    /// How grey the cells with a shade are, in percents: a table has one shade.
    fn shade(&mut self, rows: &[&Row]) -> Option<u8> {
        let mut shade = None;
        for cell in rows.iter().flat_map(|row| &row.cells) {
            let Some(own) = grey(cell.fill) else { continue };
            let Color::Rgb(rgb) = cell.fill else { continue };
            let is_grey = rgb.red == rgb.green && rgb.green == rgb.blue;
            if *shade.get_or_insert(own) != own || !is_grey {
                self.lose(What::Table, How::Approximated);
            }
        }
        for cell in rows.iter().flat_map(|row| &row.cells) {
            let borders = [&cell.borders.top, &cell.borders.right, &cell.borders.bottom, &cell.borders.left];
            if borders
                .into_iter()
                .flatten()
                .any(|border| !matches!(border.color, Color::Auto | Color::Rgb(Rgb::BLACK)))
            {
                self.lose(What::Table, How::Approximated);
            }
        }
        shade
    }
}

/// How grey a cell with this colour is, in percents, if it has one that is to be seen.
fn grey(fill: Color) -> Option<u8> {
    let Color::Rgb(rgb) = fill else { return None };
    let [red, green, blue] = rgb.to_bytes().map(u32::from);
    let light = (red * 30 + green * 59 + blue * 11 + 50) / 100;
    let shade = ((255 - light.min(255)) * 200 / 255).div_ceil(2) as u8;
    (shade > 0).then_some(shade)
}

/// The number of a line around a cell.
fn line_of(border: Option<Border>) -> u16 {
    let Some(border) = border else { return 0 };
    match border.kind {
        BorderKind::Double => DOUBLE,
        BorderKind::Dotted => DOTTED,
        BorderKind::Dashed => DASHED,
        _ => match units(border.width) {
            ..=35 => SINGLE,
            36..=90 => THICK,
            _ => EXTRA_THICK,
        },
    }
}

/// The lines in each column of each row. A line between two cells is above or left of the second.
fn lines(places: &[Vec<Place<'_>>], columns: usize) -> Vec<Vec<Lines>> {
    let mut rows = vec![vec![[0; 4]; columns]; places.len()];
    for (r, places) in places.iter().enumerate() {
        for place in places.iter().filter(|place| !place.is_below) {
            let Some(cell) = place.cell else { continue };
            let last = (r + place.rows).min(rows.len()) - 1;
            let Sides { top, right, bottom, left } = cell.borders;
            for column in place.from..place.from + place.span {
                rows[r][column][0] = line_of(top);
                rows[last][column][2] = line_of(bottom);
            }
            for row in &mut rows[r..=last] {
                row[place.from][1] = line_of(left);
                row[place.from + place.span - 1][3] = line_of(right);
            }
        }
    }
    for row in &mut rows {
        for column in 1..columns {
            let line = std::mem::take(&mut row[column - 1][3]);
            row[column][1] = row[column][1].max(line);
        }
    }
    for r in 1..rows.len() {
        for column in 0..columns {
            let line = std::mem::take(&mut rows[r - 1][column][2]);
            rows[r][column][0] = rows[r][column][0].max(line);
        }
    }
    rows
}

/// Words with a count before those that come more often.
fn in_short(words: impl Iterator<Item = u16>) -> Vec<u16> {
    let mut short: Vec<(u16, u16)> = Vec::new();
    for word in words {
        match short.last_mut() {
            Some((count, last)) if *last == word => *count += 1,
            _ => short.push((1, word)),
        }
    }
    let with_count = |(count, word)| [(count > 1).then_some(COUNT | count), Some(word)];
    short.into_iter().flat_map(with_count).flatten().collect()
}

/// What codes say of a row: whether it is as high as its text, its height, and its lines after their length.
fn of_row((flags, height, words): &(u8, u16, Vec<u16>)) -> Vec<u8> {
    let mut data = vec![*flags];
    data.extend(height.to_le_bytes());
    data.push(0x80 | (2 * words.len()) as u8);
    data.extend(words.iter().flat_map(|word| word.to_le_bytes()));
    data
}

/// The room in the cells of a row.
fn room_in(row: &Row) -> Sides<i32> {
    row.padding.map(|room| units(room).max(0))
}
