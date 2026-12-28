//! Tables, whose cells all stand between the same edges.

use super::held::ONE;
use super::inlines::{Inside, box_data};
use super::*;
use crate::grid::{Grid, Place, is_empty};

/// So many columns WordPerfect has at most.
const MOST_COLUMNS: usize = 64;

/// Codes in the code for a cell, each of which ends with itself.
const ROW: u8 = 0x80;
const CELL: u8 = 0x84;
const SPAN: u8 = 0x85;
const BARE: u8 = 0x8b;
/// The code for the end of a line, a cell or a table has nothing in it of where it is on the page, or nothing else at all.
const NOTHING_MORE: [u8; 3] = [1, 0, 0x20];

/// The lines between the cells of a table, one for each column and for each row. `None` is for one within a cell, that has no line.
struct Net {
    columns: usize,
    /// Above each row, and below the last one.
    above: Vec<Option<Line>>,
    /// Left of each column, and right of the last one.
    left: Vec<Option<Line>>,
}

/// A line around a cell, or that there is none.
type Line = Option<Border>;

impl Net {
    fn new(places: &[Vec<Place<'_>>], columns: usize) -> Net {
        let rows = places.len();
        let mut net = Net {
            columns,
            above: vec![Some(None); (rows + 1) * columns],
            left: vec![Some(None); rows * (columns + 1)],
        };
        for (r, places) in places.iter().enumerate() {
            for place in places {
                let to = place.from + place.span;
                for column in place.from + 1..to {
                    net.left[r * (columns + 1) + column] = None;
                }
                if place.is_below {
                    net.above[r * columns + place.from..r * columns + to].fill(None);
                }
            }
        }
        // The sides of the cell that started last in each column.
        let mut around = vec![Sides::default(); columns];
        for (r, places) in places.iter().enumerate() {
            for place in places {
                let mut sides = place.cell.map(|cell| cell.borders).unwrap_or_default();
                // The first of joined cells says what is around all of them, but for what the others say of themselves.
                if place.is_below {
                    let first = around[place.from];
                    let Sides { top, right, bottom, left } = sides;
                    sides = Sides {
                        top,
                        right: right.or(first.right),
                        bottom: bottom.or(first.bottom),
                        left: left.or(first.left),
                    };
                } else {
                    around[place.from] = sides;
                }
                let to = place.from + place.span;
                for column in place.from..to {
                    more(&mut net.above[r * columns + column], sides.top);
                    more(&mut net.above[(r + 1) * columns + column], sides.bottom);
                }
                more(&mut net.left[r * (columns + 1) + place.from], sides.left);
                more(&mut net.left[r * (columns + 1) + to], sides.right);
            }
        }
        net
    }

    /// The line above a cell in this row, if it is the same all along.
    fn above(&self, row: usize, place: &Place<'_>) -> Option<Line> {
        let from = row * self.columns + place.from;
        same(self.above[from..from + place.span].iter().copied())
    }

    /// The line below a cell in this row, if one is the same all along where the cells below say nothing of theirs: what those
    /// say goes before it.
    fn below(&self, row: usize, place: &Place<'_>, next: Option<&[Place<'_>]>) -> Option<Line> {
        let from = (row + 1) * self.columns;
        let to = place.from + place.span;
        let is_next = |cell: &&Place<'_>| cell.from < to && place.from < cell.from + cell.span;
        let silent =
            next.into_iter().flatten().filter(is_next).filter(|cell| self.above(row + 1, cell).is_none());
        let mut silent =
            silent.flat_map(|cell| cell.from.max(place.from)..(cell.from + cell.span).min(to)).peekable();
        match silent.peek() {
            Some(_) => same(silent.map(|column| self.above[from + column])),
            None => same((place.from..to).map(|column| self.above[from + column])),
        }
    }

    /// How many cells there are of which a line below cannot be said, not even by the cells there.
    fn lost(&self, places: &[Vec<Place<'_>>]) -> usize {
        let mut count = 0;
        for (r, pair) in places.windows(2).enumerate() {
            let is_silent = pair[1].iter().any(|cell| self.above(r + 1, cell).is_none());
            if is_silent {
                let is_lost = |cell: &&Place<'_>| {
                    let to = cell.from + cell.span;
                    let mut next =
                        pair[1].iter().filter(|next| next.from < to && cell.from < next.from + next.span);
                    self.below(r, cell, Some(&pair[1])).is_none()
                        && next.any(|next| !next.is_below && self.above(r + 1, next).is_none())
                };
                count += pair[0].iter().filter(is_lost).count();
            }
        }
        count
    }
}

/// The room at the left and the right in the cells of a row.
fn room_in(row: &Row) -> [i32; 2] {
    [row.padding.left, row.padding.right].map(|room| units(room).max(0))
}

/// Whether there is a note in these blocks, or in a table in them.
fn has_notes(blocks: &[Block]) -> bool {
    fn is_note(inline: &Inline) -> bool {
        match &inline.kind {
            InlineKind::Note(_) => true,
            InlineKind::Field(field) => field.result.iter().any(is_note),
            _ => false,
        }
    }
    blocks.iter().any(|block| match block {
        Block::Paragraph(p) => p.typed_label().iter().chain(&p.inlines).any(is_note),
        Block::Table(table) => {
            table.rows.iter().flat_map(|row| &row.cells).any(|cell| has_notes(&cell.blocks))
        }
    })
}

/// The line that all of these are, if there is one. One that is within a cell is none.
fn same(mut lines: impl Iterator<Item = Option<Line>>) -> Option<Line> {
    let first = lines.next()?;
    first.filter(|_| lines.all(|line| line == first))
}

/// Of the lines that two cells have in the same place it is the one that is more to be seen.
fn more(line: &mut Option<Line>, other: Line) {
    let weight = |line: Line| {
        line.map(|line| (line.width, line.kind == BorderKind::Double, line.color != Color::Auto))
    };
    if let Some(line) = line
        && weight(other) > weight(*line)
    {
        *line = other;
    }
}

impl<'a> Writer<'a> {
    pub(super) fn table(&mut self, table: &'a Table) -> Result<(), Error> {
        self.budget.memory(table.rows.len() * size_of::<&Row>())?;
        // A row without cells is nothing.
        let rows: Vec<&Row> = table.rows.iter().filter(|row| !row.cells.is_empty()).collect();
        let Some(first) = rows.first() else { return Ok(()) };
        if self.out.in_cell {
            return self.in_box(table, &rows);
        }
        let first_block = first.cells.first().and_then(|cell| cell.blocks.first());
        if self.out.is_main()
            && matches!(first_block, Some(Block::Paragraph(p)) if p.props.page_break_before == Some(true))
            && !(self.out.end == Some(End::Page) || self.out.end.is_none() && self.out.is_fresh)
        {
            self.end_with(End::Page);
        }
        self.start_block();
        self.out.attributes_off(0);
        self.start_kept();
        self.out.shows = true;
        self.write_table(&rows)
    }

    /// A table in a cell. WordPerfect has it in a box, that stands like a letter in a line of its own.
    fn in_box(&mut self, table: &'a Table, rows: &[&'a Row]) -> Result<(), Error> {
        let width = self.out.frame.width();
        if self.out.kind == Kind::Main
            && rows.iter().flat_map(|row| &row.cells).any(|cell| has_notes(&cell.blocks))
        {
            // There are no notes in a box, and the text matters more than the table.
            return self.as_text(rows);
        }
        // Places in it are counted from its own edge.
        let frame = Frame { edges: [0, width], is_fixed: true };
        let (text, _) = self.apart(Kind::Box, frame, |writer| {
            // Some programs have a font of their own for boxes if none is said.
            let Out { now, text, .. } = &mut writer.out;
            now.put_font(now.face.size, text);
            writer.table(table)
        })?;
        let text = self.store.add(Packet::of_text(&text));
        let style = self.box_style(Inside::Text);
        self.start_block();
        let stand = Held { indents: [0; 2], first_line: 0, alignment: 0, ..self.out.now.clone() };
        self.out.stand(Held { spacing: ONE, height: [0; 2], below: (ONE, 0), ..stand });
        self.budget.memory(256)?;
        let data = box_data(Inside::Text, [width.max(1), 0]);
        put(0xdf, 0, &[style, text, 0], &data, &[], &mut self.out.text);
        (self.out.shows, self.out.end) = (true, Some(End::Line));
        Ok(())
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

    fn write_table(&mut self, rows: &[&'a Row]) -> Result<(), Error> {
        let frame = self.out.frame;
        let Grid { edges, places, lost } = Grid::new(rows, MOST_COLUMNS, &mut self.budget)?;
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
            _ => (frame.edges[0] + edges[0]).max(1),
        };
        let padding = room_in(first);
        let is_other = |row: &&&Row| room_in(row) != padding || row.alignment != first.alignment;
        for _ in 0..lost as usize + rows.iter().filter(is_other).count() {
            self.lose(What::Table, How::Approximated);
        }
        for _ in rows.iter().filter(|row| row.padding.top.max(row.padding.bottom) > Length::ZERO) {
            // Cells have room beside their text only.
            self.lose(What::Table, How::Approximated);
        }
        for _ in rows.iter().filter(|row| row.keep_together) {
            // Whether a row goes on on the next page is up to the program.
            self.lose(What::Table, How::Dropped);
        }

        // WordPerfect counts tables with letters.
        self.tables = self.tables.saturating_add(1);
        let number = self.store.once(packets::TABLE_NUMBER, 0, self.tables.to_le_bytes().to_vec());
        let name = format!("Table_{}", NumberKind::UpperLetter.show(self.tables.into(), None));
        let (name, _) = inlines::word_string(&name);
        let mut names = with_words(&[name.len() as u16 + 6, 0]);
        names.extend(name);
        names.extend([0, 0]);
        let name = self.store.once(packets::TABLE_NAME, 0, names);
        let mut data = vec![0, place];
        data.extend(held::word(if place == 4 { left } else { 0 }).to_le_bytes());
        // The rest is as the program has it for every table.
        data.extend([0, 0, 0, 100, 2, 0, 0, 0]);
        put_with(3, 0xd4, 0x2a, &[number, 0, 0, name], &data, &[], &mut self.out.text);
        for pair in edges.windows(2) {
            let [before, after] = padding.map(held::word);
            let mut data = vec![0];
            data.extend(with_words(&[held::word(pair[1] - pair[0]), before, after, 0, 0]));
            // Two digits after a decimal point.
            data.push(0x20);
            data.resize(17, 0);
            put(0xd4, 0x2c, &[], &data, &[], &mut self.out.text);
        }
        put_with(3, 0xd4, 0x2b, &[], &[], &[], &mut self.out.text);

        self.budget.memory(rows.len().saturating_mul(2 * columns + 1) * size_of::<Option<Line>>())?;
        let net = Net::new(&places, columns);
        for _ in 0..net.lost(&places) {
            self.lose(What::Table, How::Approximated);
        }
        let around = self.out.now.clone();
        self.out.in_cell = true;
        for (r, (row, here)) in rows.iter().zip(&places).enumerate() {
            for (i, place) in here.iter().enumerate() {
                // The last row is with the one above it, whatever comes after it.
                let is_kept = if r + 1 == rows.len() {
                    self.out.goes_on || self.out.is_held
                } else {
                    place.cell.or(row.cells.first()).is_some_and(|cell| self.is_kept(cell))
                };
                let row = (i == 0).then_some(*row);
                self.start_cell(row, r, place, places.get(r + 1).map(|next| &next[..]), &net)?;
                let start = left + edges[place.from] - edges[0] + padding[0];
                let end = left + edges[place.from + place.span] - edges[0] - padding[1];
                self.out.frame = Frame { edges: [start, end.max(start + 1)], is_fixed: true };
                self.cell(place, is_kept, &around)?;
            }
        }
        // There is a short code for this too, 0xbf, but WordPerfect itself does not write it.
        put(0xd0, 0x11, &[], &NOTHING_MORE, &[], &mut self.out.text);
        (self.out.in_cell, self.out.is_empty_line) = (false, false);
        (self.out.after, self.out.is_after_table) = (After::Table, true);
        self.out.frame = frame;
        self.out.end = None;
        self.out.now.alignment = around.alignment;
        // Each cell took over what held around the table, or did not.
        self.out.also = Some(around);
        Ok(())
    }

    /// Puts the code that a cell starts with, and a row if it is the first one in it.
    fn start_cell(
        &mut self,
        row: Option<&Row>,
        r: usize,
        place: &Place<'a>,
        next: Option<&[Place<'a>]>,
        net: &Net,
    ) -> Result<(), Error> {
        let (from, to) = (place.from, place.from + place.span);
        let mut says = NOTHING_MORE.to_vec();
        if let Some(row) = row {
            let (is_fixed, height) = match row.height {
                RowHeight::Auto => (false, 0),
                RowHeight::AtLeast(height) => {
                    if height > Length::ZERO {
                        self.lose(What::Table, How::Approximated);
                    }
                    (false, 0)
                }
                RowHeight::Exactly(height) => (true, held::word(units(height).max(1))),
            };
            if is_fixed || row.heading {
                let [low, high] = height.to_le_bytes();
                says.extend([ROW, u8::from(is_fixed) << 1 | u8::from(row.heading) << 2, low, high, ROW]);
            }
        }
        let cell = place.cell.filter(|_| !place.is_below);
        let align = match cell.map(|cell| cell.align) {
            Some(VerticalAlign::Middle) => 1,
            Some(VerticalAlign::Bottom) => 2,
            _ => 0,
        };
        let alignment = cell.map_or(0, |cell| self.first_alignment(cell));
        if align != 0 || alignment != 0 {
            // Where the text stands is said here, and the attributes are not.
            says.extend([CELL, 2, alignment, align, 0, 0, 0, 0, CELL]);
        }
        if place.span > 1 || place.rows > 1 || place.is_below {
            let below = if place.is_below { 0x80 } else { 0 };
            says.extend([SPAN, place.span as u8 | below, place.rows.min(127) as u8, SPAN]);
        }

        // What a line on one side of it is like that is not the same all along is said by the cells on that side.
        let left = |column: usize| net.left[r * (net.columns + 1) + column];
        let sides = [net.above(r, place), left(from), net.below(r, place, next), left(to)];
        let mut packets = [0; 5];
        let mut bare = 0;
        // Bits for the top, the left, the bottom and the right.
        for ((packet, side), bit) in packets.iter_mut().zip(sides).zip([4, 1, 8, 2]) {
            match side {
                None => {}
                Some(None) => bare |= bit,
                Some(Some(line)) => *packet = self.line_packet(line),
            }
        }
        if bare != 0 {
            says.extend([BARE, bare, BARE]);
        }
        packets[4] = place.cell.map_or(0, |cell| self.fill_packet(cell.fill));
        let count = packets.iter().rposition(|&packet| packet != 0).map_or(0, |last| last + 1);
        let which = if row.is_some() { 0x0b } else { 0x0a };
        self.budget.memory(64)?;
        put(0xd0, which, &packets[..count], &says, &[], &mut self.out.text);
        Ok(())
    }

    fn first_alignment(&self, cell: &Cell) -> u8 {
        match cell.blocks.first() {
            Some(Block::Paragraph(p)) => self.alignment_of(p),
            _ => 0,
        }
    }

    /// Writes the text of a cell.
    fn cell(&mut self, place: &Place<'a>, is_kept: bool, around: &Held) -> Result<(), Error> {
        if self.out.kind == Kind::Main && is_kept != self.out.is_held {
            if is_kept {
                self.out.start_block()
            } else {
                self.out.end_block()
            }
            self.out.is_held = is_kept;
        }
        let cell = place.cell.filter(|_| !place.is_below);
        let alignment = cell.map_or(0, |cell| self.first_alignment(cell));
        self.out.end = None;
        self.out.also = Some(Held { alignment, ..around.clone() });
        self.out.now.alignment = alignment;
        if let Some(cell) = cell {
            self.blocks(&cell.blocks)?;
            for cell in place.more.iter().filter(|cell| !is_empty(cell)) {
                self.blocks(&cell.blocks)?;
            }
        } else {
            // What held in the last cell may be more than this one has room for.
            self.out.stand(Held { indents: [0; 2], first_line: 0, ..self.out.now.clone() });
        }
        self.out.attributes_off(0);
        self.out.end = None;
        Ok(())
    }
}
