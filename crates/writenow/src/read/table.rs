//! Tables. In WriteNow each cell has its place in the table, and in the model it is in a row.

use std::collections::BTreeSet;

use docmeleon_core::{Budget, Color, Error, Length, Unit};
use docmeleon_text::{
    Alignment as Is, Block, Border, BorderKind, Cell, CellJoin, Paragraph, Row, RowHeight, Sides, Table,
};

use super::shapes::{PADDING, Shapes};
use crate::items::{self, Alignment, Ruler};

/// A table of cells with their text, that stands as a line of text with this ruler would. A row starts wherever a cell does.
pub(super) fn table(
    cells: Vec<(items::Cell, Vec<Block>)>,
    ruler: &Ruler,
    shapes: &Shapes,
    budget: &mut Budget,
) -> Result<Table, Error> {
    let mut cells: Vec<([i32; 4], items::Cell, Option<Vec<Block>>)> =
        cells.into_iter().map(|(cell, blocks)| (place(&cell), cell, Some(blocks))).collect();
    let alignment = match ruler.alignment {
        Alignment::Left | Alignment::Justify => Is::Left,
        Alignment::Center => Is::Center,
        Alignment::Right => Is::Right,
    };
    let edges = [cells.iter().map(|cell| cell.0[1]).min(), cells.iter().map(|cell| cell.0[3]).max()];
    let [table_left, table_right] = edges.map(Option::unwrap_or_default);
    // The lines are in the order of the file, so of cells at one height the one before the other has its text before it.
    cells.sort_by_key(|cell| (cell.0[0], cell.0[1]));
    let tops: BTreeSet<i32> = cells.iter().map(|cell| cell.0[0]).collect();
    let tops: Vec<i32> = tops.into_iter().collect();
    let mut table = Table::default();
    let (mut next, mut active) = (0, Vec::<usize>::new());
    for (r, &top) in tops.iter().enumerate() {
        budget.work(active.len() + 1)?;
        active.retain(|&i| cells[i].0[2] - 1 > top);
        while cells.get(next).is_some_and(|cell| cell.0[0] == top) {
            active.push(next);
            next += 1;
        }
        active.sort_by_key(|&i| cells[i].0[1]);
        budget.memory(size_of::<Row>() + 2 * active.len() * size_of::<Cell>())?;
        let below = tops.get(r + 1).copied();
        let last = active.iter().map(|&i| cells[i].0[2] - 1).max().unwrap_or(top + 1);
        let first = active.first().map_or(table_left, |&i| cells[i].0[1]);
        // Only a row that starts at the left can start further in; others have a cell there that nobody sees.
        let mut at = if alignment == Is::Left { first } else { table_left };
        let left = match alignment {
            Is::Left => Length::new(ruler.first.into(), shapes.across) - shapes.origin[0] + points(at),
            _ => Length::ZERO,
        };
        let mut row = Row {
            alignment,
            left,
            height: RowHeight::AtLeast(points(below.unwrap_or(last) - top)),
            padding: Sides::beside(Length::points(PADDING)),
            keep_together: true,
            ..Row::default()
        };
        for &i in &active {
            let (place, cell, blocks) = &mut cells[i];
            let [from, _, bottom, to] = *place;
            debug_assert!(from <= top);
            let start = place[1].max(at);
            if start > at {
                row.cells.push(empty(start - at));
            }
            // A cell ends at the line that is the first of the next. Two at one place are in a damaged file only.
            let end = (to - 1).max(start + 1);
            let join = match (from == top, below.is_some_and(|below| bottom - 1 > below)) {
                (true, false) => CellJoin::None,
                (true, true) => CellJoin::First,
                (false, _) => CellJoin::WithAbove,
            };
            let [above, right, under, left] = cell.lines.map(border);
            row.cells.push(Cell {
                width: points(end - start),
                join,
                borders: Sides { top: above, right, bottom: under, left },
                fill: shapes.fill(cell.fill),
                blocks: blocks.take().unwrap_or_else(|| vec![Block::Paragraph(Paragraph::default())]),
                ..Cell::default()
            });
            at = end;
        }
        if alignment != Is::Left && at < table_right - 1 {
            row.cells.push(empty(table_right - 1 - at));
        }
        table.rows.push(row);
    }
    Ok(table)
}

fn points(n: i32) -> Length {
    Length::points(n.into())
}

/// A cell where the table has none.
fn empty(width: i32) -> Cell {
    Cell {
        width: points(width),
        fill: Color::Auto,
        blocks: vec![Block::Paragraph(Paragraph::default())],
        ..Cell::default()
    }
}

/// The place of a cell, with its edges in order and room between them, as only a damaged file has not.
fn place(cell: &items::Cell) -> [i32; 4] {
    let [top, left, bottom, right] = cell.place.map(i32::from);
    let mend = |a: i32, b: i32| {
        let from = a.min(b).max(0);
        [from, a.max(b).max(from + 2)]
    };
    let ([top, bottom], [left, right]) = (mend(top, bottom), mend(left, right));
    [top, left, bottom, right]
}

/// A line along a cell. What has higher bits is a line inside a table, or what a cell has of that of the next.
fn border(line: u8) -> Option<Border> {
    let quarters = |n: i64| Length::new(n, Unit::QUARTER_POINT);
    let (kind, width) = match line & 0x7f {
        0 => return None,
        n if n & 0x20 != 0 => (BorderKind::Single, quarters(1)),
        3 => (BorderKind::Single, quarters(8)),
        // Half of one is what each cell has of a double line between them.
        5 | 2 => (BorderKind::Double, quarters(4)),
        n if n & 0x30 == 0x10 => (BorderKind::Dotted, quarters(4)),
        _ => (BorderKind::Single, quarters(4)),
    };
    Some(Border { kind, width, color: Color::Auto })
}
