//! Areas and cells: which of them are paragraphs, which are tables, and in what order the text of those on one page is.

use docmeleon_core::{Color, Error, How, Length, Place, Rgb, What};
use docmeleon_text::{
    Block, Border, BorderKind, Cell as TableCell, LineSpacing, Paragraph, Row, RowHeight, Sides, Table,
};

use crate::file::{Area, Cell, long, word};
use crate::read::Reader;
use crate::story::{Placed, Stand};

/// Less than this, in twentieths of a point, is no indent but how the program rounds.
const SLACK: i64 = 20;
/// How thick the lines between the cells of a group are; the file does not say it.
const THIN: i64 = 10;
/// The sides of a cell that are at the outside of a group.
const TOP: u8 = 1;
const BOTTOM: u8 = 2;
const LEFT: u8 = 4;
const RIGHT: u8 = 8;

fn length(bytes: &[u8], at: usize) -> i64 {
    // No page is larger; what is negative or beyond is damage.
    i64::from(long(bytes, at).cast_signed()).clamp(-100_000, 100_000)
}

/// Nothing, if it is hardly anything.
fn snap(n: i64) -> i64 {
    if n.abs() <= SLACK { 0 } else { n }
}

/// A colour of the many ways to fill, and whether it is only near.
fn grey(shade: u8) -> Option<(Color, bool)> {
    // Dots of eight densities; then lines up, across and aslant, half a tone, and all.
    let white = match shade {
        0 | 1 => return None,
        2 => 90,
        3..=8 => 100 - 100 * (u32::from(shade) - 1) / 8,
        9 => 6,
        10..=15 => 75,
        19 => 0,
        _ => 50,
    };
    let part = (white * 255 / 100) as u8;
    let color = if white == 0 { Rgb::BLACK } else { Rgb::from_bytes([part; 3]) };
    Some((Color::Rgb(color), shade > 9 && shade != 19))
}

/// What a cell says of itself, in twentieths of a point.
#[derive(Clone, Copy, Debug)]
struct Shape {
    /// From the cell before it, or from the edge of its area.
    left: i64,
    /// How wide the text of a column is.
    width: i64,
    columns: i64,
    gap: i64,
    /// Between its edges and its text: left, top, right, bottom.
    room: [i64; 4],
    shade: u8,
    line: i64,
    line_shade: u8,
    outside: u8,
}

impl Shape {
    fn of(cell: &Cell<'_>) -> Shape {
        let head = cell.head;
        Shape {
            left: length(head, 0x32),
            width: length(head, 0x16),
            columns: i64::from(head[0x15]) + 1,
            gap: length(head, 0x2e),
            room: [0x1e, 0x22, 0x26, 0x2a].map(|at| length(head, at)),
            shade: head[0x11],
            line: word(head, 0x3e).into(),
            line_shade: head[0x43],
            outside: head[0x45],
        }
    }

    /// How wide the text of all columns is.
    fn text(&self) -> i64 {
        self.width * self.columns + self.gap * (self.columns - 1)
    }

    /// From edge to edge, with its border.
    fn whole(&self) -> i64 {
        let sides = i64::from(self.outside & LEFT != 0) + i64::from(self.outside & RIGHT != 0);
        self.text() + self.room[0] + self.room[2] + sides * self.line
    }
}

/// What an area says of itself.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Spot {
    pub x: i64,
    pub y: i64,
    pub width: i64,
    pub height: i64,
    /// On every which page it is, from which to which, counted from 0.
    step: i64,
    from: i64,
    to: i64,
    shade: u8,
    /// How thick its border is, how much room there is inside it, of how many lines it is, how thick the first is, whether it has
    /// round corners or is a meander, and how grey it is.
    border: i64,
    inner: i64,
    lines: u8,
    line: i64,
    way: u8,
    line_shade: u8,
}

impl Spot {
    pub(crate) fn of(area: &Area<'_>) -> Spot {
        let head = area.head;
        Spot {
            x: length(head, 0x14),
            y: length(head, 0x18),
            width: length(head, 0xc),
            height: length(head, 0x10),
            step: head[3].into(),
            from: length(head, 4),
            to: length(head, 8),
            shade: head[0x1c],
            border: length(head, 0x68).max(0),
            inner: length(head, 0x58).max(0),
            lines: head[0x70],
            line: word(head, 0x40).into(),
            way: head[0x71],
            line_shade: head[0x72],
        }
    }

    pub(crate) fn page(&self) -> usize {
        usize::try_from(self.from).unwrap_or(0)
    }

    pub(crate) fn is_on(&self, page: i64) -> bool {
        let is_there = (self.from..=self.to.max(-1)).contains(&page);
        is_there && (page == self.from || self.step > 0 && (page - self.from) % self.step == 0)
    }

    /// Whether it is there on so many pages that it is a header or a footer.
    pub(crate) fn repeats(&self) -> bool {
        self.step > 0 && self.to - self.from >= 2 * self.step
    }

    pub(crate) fn is_in_upper_half(&self, height: i64) -> bool {
        2 * self.y + self.height < height
    }

    pub(crate) fn has_border(&self) -> bool {
        // Without a first line there is none, though the file can still say how thick all was.
        self.line > 0 && self.lines > 0
    }

    pub(crate) fn has_shade(&self) -> bool {
        self.shade > 1
    }

    fn is_open(&self) -> bool {
        !self.has_border() && !self.has_shade()
    }
}

/// Cells with columns are sections of their own.
pub(crate) struct Piece {
    pub columns: i64,
    pub gap: i64,
    pub blocks: Vec<Placed<Block>>,
}

impl Piece {
    fn new(columns: i64, gap: i64) -> Piece {
        Piece { columns, gap, blocks: Vec::new() }
    }
}

/// The smallest room at the left and at the right of the texts of an area, where it is that of the cells themselves.
pub(crate) fn usual_room(area: &Area<'_>) -> [i64; 2] {
    let width = Spot::of(area).width;
    let of = |room: i64| (0..=120).contains(&room).then_some(room);
    let ends = area.rows.iter().filter_map(|row| {
        let shapes = || row.iter().map(Shape::of);
        let first = shapes().next()?;
        let all: i64 = shapes().map(|shape| shape.left + shape.whole()).sum();
        let last = shapes().next_back()?;
        Some([of(first.left + first.room[0]), of(width - all + last.room[2])])
    });
    let ends: Vec<[Option<i64>; 2]> = ends.collect();
    [0, 1].map(|side| ends.iter().filter_map(|end| end[side]).min().unwrap_or(60))
}

/// A paragraph that is nothing but room.
pub(crate) fn room(height: i64) -> Paragraph {
    let mut paragraph = Paragraph::default();
    paragraph.props.line_spacing = Some(LineSpacing::Exactly(Length::twips(height.clamp(SLACK, 30_000))));
    paragraph
}

impl<'a> Reader<'a> {
    fn fill(&mut self, shade: u8) -> Color {
        let Some((color, is_near)) = grey(shade) else { return Color::Auto };
        if is_near {
            self.losses.add(What::Table, How::Approximated, Place::Document);
        }
        color
    }

    fn line(&mut self, width: i64, shade: u8) -> Border {
        Border { kind: BorderKind::Single, width: Length::twips(width), color: self.fill(shade) }
    }

    /// The rows of an area, whose left edge is at `x` from that of a text that is `width` wide.
    pub(crate) fn rows(
        &mut self,
        area: &Area<'a>,
        x: i64,
        width: i64,
        has_columns: bool,
    ) -> Result<Vec<Piece>, Error> {
        let mut pieces = vec![Piece::new(1, 0)];
        let mut page = 0;
        // What an area is filled with is behind it already, if it is not that of the text.
        for row in &area.rows {
            let [only] = &row[..] else {
                if !row.is_empty() {
                    self.budget.memory(size_of::<Placed<Block>>())?;
                    let row = self.row(row, x, page)?;
                    page = row.to;
                    last(&mut pieces, 1, 0).blocks.push(row);
                }
                continue;
            };
            let shape = Shape::of(only);
            if shape.line > 0 || shape.shade > 1 {
                let row = self.row(row, x, page)?;
                page = row.to;
                last(&mut pieces, 1, 0).blocks.push(row);
                continue;
            }
            let columns = if has_columns { shape.columns } else { 1 };
            if shape.columns > columns {
                self.losses.add(What::Section, How::Approximated, Place::Byte(only.place as u64));
            }
            let left = snap(x + shape.left + shape.room[0]);
            let right = snap(width - (x + shape.left + shape.room[0] + shape.text()));
            if columns > 1 && (left != 0 || right != 0) {
                self.losses.add(What::Section, How::Approximated, Place::Byte(only.place as u64));
            }
            // The edges of the columns are those of the text.
            let [left, right] = if columns > 1 { [0; 2] } else { [left, right] };
            let stand = Stand { left, right, width: shape.width, above: shape.room[1], below: shape.room[3] };
            let story = self.story(only, stand, page)?;
            page = story.last().map_or(page, |paragraph| paragraph.to);
            let blocks = &mut last(&mut pieces, columns, shape.gap).blocks;
            blocks.extend(story.into_iter().map(|one| Placed {
                what: Block::Paragraph(one.what),
                from: one.from,
                to: one.to,
            }));
        }
        pieces.retain(|piece| !piece.blocks.is_empty());
        Ok(pieces)
    }

    /// A row of cells as that of a table.
    fn row(&mut self, cells: &[Cell<'a>], x: i64, page: usize) -> Result<Placed<Block>, Error> {
        let shapes: Vec<Shape> = cells.iter().map(Shape::of).collect();
        self.budget.memory(3 * cells.len() * size_of::<TableCell>())?;
        let room = shapes[0].room;
        let mut row = Row {
            left: Length::twips(snap(x + shapes[0].left + room[0]) - room[0]),
            padding: Sides {
                top: Length::twips(room[1].max(0)),
                right: Length::twips(room[2].max(0)),
                bottom: Length::twips(room[3].max(0)),
                left: Length::twips(room[0].max(0)),
            },
            ..Row::default()
        };
        let mut to = page;
        for (n, (cell, shape)) in cells.iter().zip(&shapes).enumerate() {
            let is_open = |shape: &Shape| shape.line == 0 && shape.shade <= 1;
            if shape.columns > 1 {
                self.losses.add(What::Section, How::Approximated, Place::Byte(cell.place as u64));
            }
            // The room up to the next cell is in this one, unless one sees where it ends.
            let gap = shapes.get(n + 1).map_or(0, |next| next.left.max(0));
            let is_inside = gap <= SLACK || is_open(shape);
            let other = |side: usize| snap(shape.room[side] - room[side]);
            let stand = Stand {
                left: other(0),
                right: other(2) + if is_inside { snap(gap) } else { 0 },
                width: shape.width,
                above: other(1).max(0),
                below: other(3).max(0),
            };
            let story = self.story(cell, stand, page)?;
            to = story.last().map_or(to, |paragraph| to.max(paragraph.to));
            let width = shape.whole() + if is_inside { gap } else { 0 };
            let borders = if shape.line == 0 {
                Sides::default()
            } else {
                let thick = self.line(shape.line, shape.line_shade);
                let thin = self.line(THIN, 0);
                let side = |bit: u8| Some(if shape.outside & bit != 0 { thick } else { thin });
                Sides { top: side(TOP), right: side(RIGHT), bottom: side(BOTTOM), left: side(LEFT) }
            };
            let fill = self.fill(shape.shade);
            let blocks = story.into_iter().map(|one| Block::Paragraph(one.what)).collect();
            let width = Length::twips(width.max(1));
            row.cells.push(TableCell { width, borders, fill, blocks, ..TableCell::default() });
            if !is_inside {
                row.cells.push(empty_cell(gap));
            }
        }
        Ok(Placed { what: Block::Table(Table { rows: vec![row] }), from: page, to })
    }

    /// All of an area: its rows, and before or after them the areas in it.
    pub(crate) fn inside(
        &mut self,
        area: &Area<'a>,
        x: i64,
        width: i64,
        depth: usize,
    ) -> Result<Vec<Block>, Error> {
        self.budget.depth(depth)?;
        let place = Spot::of(area);
        let mut inner: [Vec<&Area<'a>>; 2] = Default::default();
        for area in &area.areas {
            self.budget.memory(size_of::<&Area<'_>>())?;
            inner[usize::from(!Spot::of(area).is_in_upper_half(place.height))].push(area);
        }
        let [above, below] = inner;
        let mut blocks = self.areas(&above, x, width, None, depth)?;
        let is_blank = !above.is_empty() || !below.is_empty();
        if !(is_blank && area.rows.iter().flatten().all(is_blank_cell)) {
            for piece in self.rows(area, x, width, false)? {
                blocks.extend(piece.blocks.into_iter().map(|one| one.what));
            }
        }
        let below = self.areas(&below, x, width, None, depth)?;
        join(&mut blocks, below, 0);
        Ok(merged(blocks))
    }

    /// Areas on one page, from the top, those beside each other in one row. With a place to start from there is as much room between
    /// them as on the page.
    pub(crate) fn areas(
        &mut self,
        areas: &[&Area<'a>],
        x: i64,
        width: i64,
        mut start: Option<i64>,
        depth: usize,
    ) -> Result<Vec<Block>, Error> {
        self.budget.depth(depth)?;
        let mut sorted: Vec<(Spot, &Area<'a>)> = areas.iter().map(|area| (Spot::of(area), *area)).collect();
        sorted.sort_by_key(|(place, _)| (place.y, place.x));
        let mut blocks: Vec<Block> = Vec::new();
        let mut rest = &sorted[..];
        while let Some((first, _)) = rest.first() {
            // Those that begin before the first is half over, and stand clear of each other.
            let middle = first.y + first.height / 2;
            let mut count = 1;
            while let Some((next, _)) = rest.get(count) {
                let is_clear = |other: &(Spot, _)| {
                    let other: Spot = other.0;
                    next.x + SLACK >= other.x + other.width || other.x + SLACK >= next.x + next.width
                };
                if next.y >= middle || !rest[..count].iter().all(is_clear) {
                    break;
                }
                count += 1;
            }
            let (group, others) = rest.split_at(count);
            rest = others;
            let made = match group {
                [(place, area)] if place.is_open() => self.inside(area, x + place.x, width, depth + 1)?,
                _ => vec![self.frames(group, x, depth)?],
            };
            let gap = match start {
                Some(start) => (first.y - start).max(0),
                None => 0,
            };
            if start.is_some() {
                start = group.iter().map(|(place, _)| place.y + place.height).max();
            }
            self.budget.memory((made.len() + 1) * size_of::<Block>())?;
            join(&mut blocks, made, gap);
        }
        Ok(blocks)
    }

    /// Areas beside each other, or one with something around or behind it, as a row of a table.
    fn frames(&mut self, group: &[(Spot, &Area<'a>)], x: i64, depth: usize) -> Result<Block, Error> {
        let mut group: Vec<_> = group.to_vec();
        group.sort_by_key(|(place, _)| place.x);
        self.budget.memory(2 * group.len() * size_of::<TableCell>() + size_of::<Row>())?;
        let height = group.iter().map(|(place, _)| place.height).max().unwrap_or(0);
        let mut row = Row {
            left: Length::twips(x + group[0].0.x),
            height: RowHeight::AtLeast(Length::twips(height.max(0))),
            ..Row::default()
        };
        let mut at = group[0].0.x;
        for (place, area) in group {
            if place.x - at > SLACK {
                row.cells.push(empty_cell(place.x - at));
            }
            at = place.x + place.width;
            let borders = if place.has_border() {
                // Round corners and meanders are gone, and so is what is between several lines.
                if place.way != 0 || place.lines > 1 {
                    self.losses.add(What::Object, How::Approximated, Place::Byte(area.place as u64));
                }
                let kind = if place.lines == 1 { BorderKind::Single } else { BorderKind::Double };
                let line = Border { kind, ..self.line(place.line, place.line_shade) };
                Sides { top: Some(line), right: Some(line), bottom: Some(line), left: Some(line) }
            } else {
                Sides::default()
            };
            let fill = self.fill(place.shade);
            // Cells stand from the outer edge, or else from the inner one, as it seems by how far they go.
            let left = area.rows.iter().filter_map(|row| row.first()).map(|cell| Shape::of(cell).left).min();
            let is_from_inside = place.has_border() && left.is_some_and(|left| left < place.border);
            let x = if is_from_inside { place.border + place.inner } else { 0 };
            let blocks = self.inside(area, x, place.width, depth + 1)?;
            let width = Length::twips(place.width.max(1));
            row.cells.push(TableCell { width, borders, fill, blocks, ..TableCell::default() });
        }
        Ok(Block::Table(Table { rows: vec![row] }))
    }
}

/// The piece that the next blocks belong to.
fn last(pieces: &mut Vec<Piece>, columns: i64, gap: i64) -> &mut Piece {
    let is_same = |piece: &Piece| columns == 1 && piece.columns == 1;
    if !pieces.last().is_some_and(is_same) {
        pieces.push(Piece::new(columns, gap));
    }
    pieces.last_mut().expect("there is one")
}

fn empty_cell(width: i64) -> TableCell {
    let blocks = vec![Block::Paragraph(Paragraph::default())];
    TableCell { width: Length::twips(width), blocks, ..TableCell::default() }
}

/// Whether there is nothing to be seen in a cell.
pub(crate) fn is_blank_cell(cell: &Cell<'_>) -> bool {
    let shape = Shape::of(cell);
    let is_blank = |letter: &u8| matches!(letter, b' ' | b'\r');
    shape.line == 0 && shape.shade <= 1 && cell.texts.iter().all(|text| text.letters.iter().all(is_blank))
}

/// Puts blocks behind others, with so much room between them. Tables do not touch.
pub(crate) fn join(blocks: &mut Vec<Block>, mut made: Vec<Block>, gap: i64) {
    let is_after_table = matches!(blocks.last(), Some(Block::Table(_)));
    match made.first_mut() {
        Some(Block::Paragraph(first)) if gap > SLACK => {
            let above = first.props.above.unwrap_or_default();
            first.props.above = Some(above + Length::twips(gap));
        }
        Some(Block::Table(_)) if gap > SLACK || is_after_table => {
            blocks.push(Block::Paragraph(room(gap)));
        }
        _ => {}
    }
    blocks.append(&mut made);
}

/// The same with rows that follow each other in one table.
pub(crate) fn merged(blocks: Vec<Block>) -> Vec<Block> {
    let mut all: Vec<Block> = Vec::with_capacity(blocks.len());
    for block in blocks {
        match (all.last_mut(), block) {
            (Some(Block::Table(above)), Block::Table(mut table)) => above.rows.append(&mut table.rows),
            (_, block) => all.push(block),
        }
    }
    all
}
