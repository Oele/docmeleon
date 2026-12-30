//! Tables, and what else holds paragraphs.

use docmeleon_core::{Color, Error, How, Length, What};
use docmeleon_text::{Alignment, Block, Border, Cell, ParaProps, Paragraph, Row, RowHeight, Sides, Table};

use crate::file::Tag;
use crate::looks::{borders, length, points};
use crate::names;
use crate::pages::Band;
use crate::read::Reader;

/// Something that holds paragraphs and tables.
#[derive(Debug, Default)]
pub(crate) struct Room {
    pub(crate) kind: RoomKind,
    pub(crate) blocks: Vec<Block>,
    /// The table that is open in it.
    pub(crate) table: Option<OpenTable>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum RoomKind {
    #[default]
    Text,
    Cell,
    /// A header or a footer, and how much memory there was before it.
    Band(Band, usize),
}

#[derive(Debug, Default)]
pub(crate) struct OpenTable {
    rows: Vec<Row>,
    /// Its first cell is at the right.
    is_backward: bool,
    height: RowHeight,
    padding: Sides<Length>,
    /// How the next cell will be of which the width is said.
    format: Format,
    /// The row that is open: how its cells are, and how many of them are filled.
    row: Option<(Vec<Cell>, usize)>,
    /// How a paragraph would stand where the first row begins: so the table stands.
    stand: ParaProps,
}

#[derive(Clone, Copy, Debug, Default)]
struct Format {
    borders: Sides<Option<Border>>,
    fill: Color,
}

impl Reader {
    /// Takes a tag if it is one of a table.
    pub(crate) fn about_table(&mut self, tag: &Tag<'_>) -> Result<bool, Error> {
        let name = tag.name();
        // Without a table of its own a cell has none of these.
        let is_after_cell = matches!(name, b"/T" | b"ROW" | b"/ROW" | b"CELL")
            && self.rooms.last().is_some_and(|room| room.kind == RoomKind::Cell && room.table.is_none());
        if is_after_cell {
            self.lose(What::Damage, How::Approximated);
            self.end_room(|kind| kind == RoomKind::Cell)?;
        }
        match name {
            b"T" | b"LT" | b"RT" => self.begin_table(name)?,
            b"/T" => self.end_table()?,
            b"CELL" => self.begin_cell()?,
            b"/CELL" => self.end_room(|kind| kind == RoomKind::Cell)?,
            b"ROW" | b"/ROW" | b"ROWHGHT" | b"CLMARG" | b"CLCOLOR" | b"CLBRDR" | b"CELLW" => {
                self.about_row(tag)?;
            }
            _ => return Ok(false),
        }
        Ok(true)
    }

    fn begin_table(&mut self, name: &[u8]) -> Result<(), Error> {
        self.end_paragraph()?;
        self.end_table()?;
        if name != b"T" {
            self.go_back(name == b"RT");
        }
        let is_backward = self.stand().right_to_left == Some(true);
        if let Some(room) = self.rooms.last_mut() {
            room.table = Some(OpenTable { is_backward, ..OpenTable::default() });
        }
        Ok(())
    }

    /// Ends the table that is open where the reader is, if there is one.
    pub(crate) fn end_table(&mut self) -> Result<(), Error> {
        self.end_paragraph()?;
        self.end_row()?;
        let Some(room) = self.rooms.last_mut() else { return Ok(()) };
        if let Some(table) = room.table.take().filter(|table| !table.rows.is_empty()) {
            self.budget.memory(size_of::<Block>())?;
            room.blocks.push(Block::Table(Table { rows: table.rows }));
        }
        Ok(())
    }

    fn about_row(&mut self, tag: &Tag<'_>) -> Result<(), Error> {
        if matches!(tag.name(), b"ROW" | b"/ROW") {
            self.end_paragraph()?;
            self.end_row()?;
        }
        self.budget.memory(size_of::<Cell>())?;
        let unit = self.unit;
        let stand = if tag.name() == b"ROW" { self.stand() } else { ParaProps::default() };
        let Some(table) = self.rooms.last_mut().and_then(|room| room.table.as_mut()) else {
            self.lose(What::Damage, How::Dropped);
            return Ok(());
        };
        let mut words = tag.words();
        let mut word = || words.next().unwrap_or_default();
        let is_known = match tag.name() {
            b"ROW" => {
                if table.rows.is_empty() {
                    table.stand = stand;
                }
                table.row = Some((Vec::new(), 0));
                true
            }
            b"/ROW" => true,
            b"ROWHGHT" => {
                let height = points(word()).filter(|height| *height >= Length::ZERO);
                let is_auto = height == Some(Length::ZERO);
                table.height = height.filter(|_| !is_auto).map_or(RowHeight::Auto, RowHeight::AtLeast);
                height.is_some()
            }
            b"CLMARG" => {
                let [top, bottom] = [word(), word()].map(points);
                let [left, right] = [word(), word()].map(|word| length(word, unit));
                let sides = Sides { top, right, bottom, left };
                let is_known = [top, right, bottom, left].iter().all(Option::is_some);
                table.padding = sides.map(Option::unwrap_or_default);
                is_known
            }
            b"CLCOLOR" => {
                let name = word();
                let fill = word().parse().ok().and_then(|light| names::color(name, Some(light)));
                table.format.fill = fill.unwrap_or_default();
                fill.is_some()
            }
            b"CLBRDR" => {
                let sides = borders(tag.words());
                table.format.borders = sides.unwrap_or_default();
                sides.is_some()
            }
            _ => {
                let width = length(word(), unit).filter(|width| *width > Length::ZERO);
                if let Some((cells, _)) = &mut table.row {
                    let Format { borders, fill } = table.format;
                    let width = width.unwrap_or_default();
                    cells.push(Cell { width, borders, fill, ..Cell::default() });
                }
                width.is_some() && table.row.is_some()
            }
        };
        if !is_known {
            self.lose(What::Table, How::Approximated);
        }
        Ok(())
    }

    fn begin_cell(&mut self) -> Result<(), Error> {
        self.end_paragraph()?;
        self.budget.depth(self.rooms.len())?;
        self.budget.memory(size_of::<Room>())?;
        let room = self.rooms.last_mut().and_then(|room| room.table.as_mut());
        let Some((cells, filled)) = room.and_then(|table| table.row.as_mut()) else {
            self.lose(What::Damage, How::Dropped);
            return Ok(());
        };
        if *filled == cells.len() {
            // One of which nothing was said is like the one before it.
            self.budget.memory(size_of::<Cell>())?;
            let like = cells.last().cloned().unwrap_or_default();
            cells.push(Cell { blocks: Vec::new(), ..like });
            self.lose(What::Damage, How::Approximated);
        }
        self.rooms.push(Room { kind: RoomKind::Cell, ..Room::default() });
        Ok(())
    }

    /// Ends the innermost room of a kind, and all that is open in it.
    pub(crate) fn end_room(&mut self, is_it: impl Fn(RoomKind) -> bool) -> Result<(), Error> {
        let Some(at) = self.rooms.iter().rposition(|room| is_it(room.kind)).filter(|&at| at > 0) else {
            self.lose(What::Damage, How::Dropped);
            return Ok(());
        };
        if at + 1 < self.rooms.len() {
            self.lose(What::Damage, How::Approximated);
        }
        self.end_rooms(at)
    }

    /// Ends rooms until there are only so many.
    pub(crate) fn end_rooms(&mut self, count: usize) -> Result<(), Error> {
        while self.rooms.len() > count.max(1) {
            self.end_table()?;
            let Some(room) = self.rooms.pop() else { break };
            let mut blocks = room.blocks;
            if blocks.is_empty() {
                self.budget.memory(size_of::<Block>())?;
                blocks.push(Block::Paragraph(Paragraph::default()));
            }
            match room.kind {
                RoomKind::Band(band, before) => self.band(band, blocks, before)?,
                _ => {
                    let table = self.rooms.last_mut().and_then(|room| room.table.as_mut());
                    if let Some((cells, filled)) = table.and_then(|table| table.row.as_mut())
                        && let Some(cell) = cells.get_mut(*filled)
                    {
                        cell.blocks = blocks;
                        *filled += 1;
                    }
                }
            }
        }
        Ok(())
    }

    fn end_row(&mut self) -> Result<(), Error> {
        let room = self.sheet.text_width();
        let Some(table) = self.rooms.last_mut().and_then(|room| room.table.as_mut()) else { return Ok(()) };
        let Some((mut cells, filled)) = table.row.take().filter(|(cells, _)| !cells.is_empty()) else {
            return Ok(());
        };
        self.budget.memory(size_of::<Row>() + (cells.len() - filled) * size_of::<Block>())?;
        for cell in &mut cells {
            if cell.blocks.is_empty() {
                cell.blocks.push(Block::Paragraph(Paragraph::default()));
            }
        }
        if table.is_backward {
            cells.reverse();
        }
        let width = cells.iter().fold(Length::ZERO, |sum, cell| sum + cell.width);
        let stand = &table.stand;
        let right = stand.right.unwrap_or_default();
        let (alignment, left) = match stand.alignment {
            Some(Alignment::Center) => (Alignment::Center, Length::ZERO),
            Some(Alignment::Right) if right == Length::ZERO => (Alignment::Right, Length::ZERO),
            // The model has only the distance from the left edge.
            Some(Alignment::Right) => (Alignment::Left, room - right - width),
            _ => (Alignment::Left, stand.left.unwrap_or_default()),
        };
        let (height, padding) = (table.height, table.padding);
        table.rows.push(Row { cells, alignment, left, height, padding, ..Row::default() });
        if filled == 0 {
            self.lose(What::Damage, How::Approximated);
        }
        Ok(())
    }
}
