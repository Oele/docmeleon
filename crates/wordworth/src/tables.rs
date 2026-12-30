//! Tables. They are large sheets of cells, of which a page shows as many as have room in a box.

use std::collections::HashMap;

use docmeleon_core::{Color, Error, Length};
use docmeleon_packing::iff::{Chunks, Name};
use docmeleon_text::{Block, Border, Cell, Paragraph, Row, RowHeight, Sides, Table};

use crate::file::{Spot, WOWO, long, place, thousandths};
use crate::pages::Frame;
use crate::read::{Reader, Text};

/// No table has more rows or columns than this.
const MOST: usize = 4096;
/// How large a letter is.
const LETTER: i64 = 6000;

/// How high the rows are, or how wide the columns.
type Sizes = Vec<i64>;

/// The form with a name among chunks.
fn form<'a>(mut chunks: Chunks<'a>, name: &Name) -> Option<Chunks<'a>> {
    chunks.find_map(|chunk| chunk.form().filter(|form| form.name == *name)).map(|form| form.chunks)
}

/// The sizes in a form of an axis. There is one more than there are rows.
fn sizes(axes: Option<Chunks<'_>>, name: &Name, count: usize) -> Sizes {
    let size = axes.and_then(|axes| form(axes, name)?.find(|chunk| chunk.name == *b"SIZE"));
    let data = size.map_or(&[][..], |chunk| chunk.data);
    (0..data.len() / 4).take(count.min(MOST)).map(|n| place(data, 4 * n)).collect()
}

/// Those that are to be seen in so much room, and at least so many. Of the last one only a part may be; less than a letter is nothing.
fn seen(sizes: &[i64], mut room: i64, least: usize) -> Sizes {
    let mut seen = Vec::new();
    for (n, &size) in sizes.iter().enumerate() {
        if n >= least && room < size.min(LETTER) {
            break;
        }
        seen.push(if n < least { size } else { size.min(room) });
        room -= size;
    }
    seen
}

impl Reader {
    /// Reads a table, from its head and the form behind that.
    pub(crate) fn table(&mut self, head: &[u8], chunks: Chunks<'_>) -> Result<Option<Table>, Error> {
        let [height, width] = [52, 56].map(|at| long(head, at) as usize);
        let axes = form(chunks, b"AXES");
        let (heights, widths) = (sizes(axes, b"RHED", height), sizes(axes, b"CHED", width));
        self.budget.memory((heights.len() + widths.len()) * size_of::<i64>())?;
        let mut cells: HashMap<(usize, usize), Vec<Block>> = HashMap::new();
        for cell in form(chunks, b"CELS").into_iter().flatten() {
            let Some(parts) = cell.form().filter(|form| form.name == *b"CELL").map(|form| form.chunks) else {
                continue;
            };
            let Some(at) = parts.clone().find(|chunk| chunk.name == *b"CLDA") else { continue };
            let at = (long(at.data, 0) as usize, long(at.data, 4) as usize);
            let mut text = Text::new(Frame::default());
            if let Some(story) = form(parts, b"WRDY").and_then(|chunks| form(chunks, &WOWO)) {
                self.story(&mut text, story)?;
            }
            if text.has_letters && at.0 < heights.len() && at.1 < widths.len() {
                self.budget.memory(size_of::<Cell>())?;
                cells.insert(at, text.blocks);
            }
        }
        let spot = Spot::of(head);
        let last = |of: fn(&(usize, usize)) -> usize| cells.keys().map(of).max().map_or(0, |last| last + 1);
        let heights = seen(&heights, spot.height, last(|at| at.0));
        let widths = seen(&widths, spot.width, last(|at| at.1));
        let (rows, columns) = (heights.len(), widths.len());
        if rows == 0 || columns == 0 {
            return Ok(None);
        }
        self.budget
            .memory(rows * (size_of::<Row>() + columns * (size_of::<Cell>() + size_of::<Paragraph>())))?;
        // A line around the table and one between its cells: the colour and the width.
        let line = |reader: &Reader, at: usize| {
            let width = place(head, at + 5);
            let color = reader.fill(long(head, at)).filter(|_| width > 0);
            let color = color.unwrap_or_default();
            (width > 0).then(|| Border { width: thousandths(width), color, ..Border::default() })
        };
        let (around, between) = (line(self, 34), line(self, 66));
        let fill = self.fill(long(head, 61)).unwrap_or(Color::Auto);
        let left = thousandths(spot.left - self.sheet.left);
        let row = |(row, height): (usize, &i64)| {
            let cell = |(column, width): (usize, &i64)| Cell {
                width: thousandths((*width).max(1000)),
                borders: Sides {
                    top: if row == 0 { around } else { between },
                    bottom: if row + 1 == rows { around } else { between },
                    left: if column == 0 { around } else { between },
                    right: if column + 1 == columns { around } else { between },
                },
                fill,
                blocks: cells
                    .remove(&(row, column))
                    .unwrap_or_else(|| vec![Block::Paragraph(Paragraph::default())]),
                ..Cell::default()
            };
            Row {
                cells: widths.iter().enumerate().map(cell).collect(),
                left,
                height: if *height > 0 { RowHeight::AtLeast(thousandths(*height)) } else { RowHeight::Auto },
                padding: Sides::beside(Length::ZERO),
                ..Row::default()
            }
        };
        Ok(Some(Table { rows: heights.iter().enumerate().map(row).collect() }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn as_many_as_have_room() {
        let sizes = [50_000, 50_000, 90_000, 90_000];
        assert_eq!(seen(&sizes, 100_000, 0), [50_000, 50_000]);
        assert_eq!(seen(&sizes, 103_000, 0), [50_000, 50_000]);
        assert_eq!(seen(&sizes, 120_000, 0), [50_000, 50_000, 20_000]);
        assert_eq!(seen(&sizes, 60_000, 3), [50_000, 50_000, 90_000]);
        assert_eq!(seen(&sizes, 900_000, 0), sizes);
    }
}
