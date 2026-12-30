//! Tables. A row is a paragraph with a code that names its cells, which are frames of their own.

use docmeleon_core::{Color, Error, How, Length, What};
use docmeleon_text::{Border, BorderKind, Cell, CellJoin, Row, RowHeight, Sides};

use crate::file::length;
use crate::looks::color;
use crate::objects::{CellHead, Kind, Object};
use crate::read::Reader;

/// How long a row is before the names of its cells.
const HEAD: usize = 16;
/// A column with this bit has no cell of its own: one beside it or above it takes its place.
const TAKEN: u32 = 0x4000_0000;
/// The bit of a border that is there.
const HAS_LINE: u8 = 1;

/// The cells of the rows above that go on in a row: for each column how many rows still, and how wide the cell is that begins there.
pub(crate) type Above = Vec<(u16, Option<Length>)>;

/// Which row of its table one is.
pub(crate) fn number(blocks: &crate::file::Blocks<'_>, data: &[u8]) -> u16 {
    blocks.order.word(data, 10)
}

impl Reader<'_> {
    /// Reads a row with its cells.
    pub(crate) fn row(&mut self, data: &[u8], place: usize, above: &mut Above) -> Result<Row, Error> {
        let order = self.blocks.order;
        let columns = usize::from(order.word(data, 8)).min(data.len().saturating_sub(HEAD) / 4);
        self.budget.memory(columns * (size_of::<Cell>() + size_of::<(u16, Option<Length>)>()))?;
        above.resize(columns, (0, None));
        let mut row = Row {
            left: length(order.long(data, 4)),
            height: RowHeight::AtLeast(length(order.long(data, 0).min(320 * 10_000))),
            ..Row::default()
        };
        let mut at = HEAD;
        for column in 0..columns {
            let id = order.long(data, at);
            at += 4;
            if id & TAKEN != 0 {
                // Four bytes of nothing follow.
                at += 4;
                let (rows, width) = &mut above[column];
                if *rows > 0 {
                    *rows -= 1;
                    if let Some(width) = *width {
                        row.cells.push(Cell { width, join: CellJoin::WithAbove, ..Cell::default() });
                    }
                }
                continue;
            }
            let objects = self.objects;
            let found = self.find(id).filter(|&index| objects.all[index].kind == Kind::Cell);
            let Some(index) = found else {
                self.lose(What::Damage, How::Dropped, place);
                continue;
            };
            let object = &objects.all[index];
            let head = object.cell(self.blocks);
            let mut cell = self.cell(object, &head);
            if head.rows > 0 {
                cell.join = CellJoin::First;
                let end = (column + 1 + usize::from(head.columns)).min(columns);
                above[column] = (head.rows, Some(cell.width));
                above[column + 1..end].fill((head.rows, None));
            }
            let room = |room: u16| length(room);
            if row.cells.is_empty() {
                let (beside, above) = (room(head.beside), room(head.above));
                row.padding = Sides { top: above, bottom: above, left: beside, right: beside };
            }
            cell.blocks = self.within(index)?;
            row.cells.push(cell);
        }
        Ok(row)
    }

    fn cell(&mut self, object: &Object<'_>, head: &CellHead) -> Cell {
        let line = |side: usize| {
            let (width, kind, number) = head.borders[side]?;
            (width > 0 && kind & HAS_LINE != 0).then(|| Border {
                kind: BorderKind::Single,
                width: length(width),
                color: color(number).unwrap_or(Color::Auto),
            })
        };
        Cell {
            width: (object.right - object.left).max(Length::points(1)),
            borders: Sides { right: line(0), bottom: line(1), left: line(2), top: line(3) },
            fill: self.fill(object),
            ..Cell::default()
        }
    }

    /// What is behind the text of a frame. Most say that it is black, and it is not: only colours that say themselves what they are
    /// can be seen.
    fn fill(&mut self, object: &Object<'_>) -> Color {
        match object.fill {
            0 | 1 => Color::Auto,
            number if number >> 24 == 1 => color(number).unwrap_or(Color::Auto),
            _ => {
                self.lose(What::Table, How::Approximated, object.place);
                Color::Auto
            }
        }
    }
}
