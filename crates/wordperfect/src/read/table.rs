//! What the codes for tables say.

use std::rc::Rc;

use docmeleon_core::{Color, Rgb};
use docmeleon_text::*;

use crate::build::state::length;
use crate::build::table::{Definition, TableColumn, TableFrame};

/// A table can have so many columns.
const MOST_COLUMNS: usize = 32;

fn word(data: &[u8], at: usize) -> Option<u16> {
    data.get(at..at + 2).map(|b| u16::from_le_bytes([b[0], b[1]]))
}

/// The table that a code defines.
pub(super) fn definition(data: &[u8]) -> Option<Definition> {
    // First comes what held before, with as many columns as the table before this one had.
    let old = usize::from(word(data, 2)?);
    let new = data.get(24 + 5 * old..)?;
    let count = usize::from(word(new, 2)?).min(MOST_COLUMNS);
    let number = |at: usize| word(new, at).map(i32::from);
    let padding = Sides { left: number(8)?, right: number(10)?, top: number(12)?, bottom: number(14)? };
    let mut columns = Vec::new();
    for i in 0..count {
        let place = *new.get(24 + 4 * count + i)? & 7;
        let (width, attributes) = (number(24 + 2 * i)?, word(new, 24 + 2 * (count + i))?);
        columns.push(TableColumn { width, padding, attributes, place });
    }
    Some(Definition {
        // Also: 3 from margin to margin, 4 at a place of its own.
        alignment: match new[0] & 7 {
            1 => Alignment::Right,
            2 => Alignment::Center,
            _ => Alignment::Left,
        },
        shade: new[1].min(100),
        left: number(6)?,
        headings: number(16)?.try_into().unwrap_or(0),
        columns,
        ..Definition::default()
    })
}

/// Starts a row, by the data of its code.
pub(super) fn start_row(table: &mut TableFrame, data: &[u8]) {
    // What held before comes first here too: a byte, a height, and lines with their length.
    let old = usize::from(data.get(3).copied().unwrap_or(0) & 0x7f);
    let new = data.get(4 + old..).unwrap_or_default();
    let (Some(&flags), Some(height), Some(&len)) = (new.first(), word(new, 1), new.get(3)) else {
        return;
    };
    let lines = new.get(4..).unwrap_or_default();
    let lines = &lines[..usize::from(len & 0x7f).min(lines.len())];
    table.row.height = match flags & 2 {
        0 if height > 0 => RowHeight::Exactly(length(height.into())),
        _ => RowHeight::Auto,
    };
    let mut count = 1;
    let mut put = |is_count: bool, value: u16| {
        if is_count {
            count = usize::from(value).min(MOST_COLUMNS);
        } else {
            table.row.borders.extend(std::iter::repeat_n(value, count));
            table.row.borders.truncate(MOST_COLUMNS);
            count = 1;
        }
    };
    if len & 0x80 != 0 {
        for value in lines.as_chunks::<2>().0.iter().map(|&b| u16::from_le_bytes(b)) {
            put(value & 0x8000 != 0, value & 0x7fff);
        }
    } else {
        // Before WordPerfect 5.1 was ready it had less of them.
        for &value in lines {
            let value = u16::from(value);
            let is_count = value & 0x80 != 0;
            put(is_count, if is_count { value & 0x7f } else { value & 0x3f | (value & 0x40) << 8 });
        }
    }
}

/// Starts a cell, by the data of its code. It gives the attributes of its text and where that stands.
pub(super) fn start_cell(frame: &mut TableFrame, data: &[u8]) -> (u16, u8) {
    let table: Rc<Definition> = frame.definition.clone();
    let byte = |at: usize| data.get(at).copied().unwrap_or(0);
    let from = usize::from(byte(1)).min(MOST_COLUMNS);
    let span = usize::from(byte(2) & 0x3f).max(1);
    let &TableColumn { attributes, place, .. } = table.columns.get(from).unwrap_or(&TableColumn::default());
    let of = |i: usize| frame.row.borders.get(i).copied().unwrap_or(0);
    let (first, last) = (of(from), of(from + span - 1));
    let fill = if first & 0x4000 != 0 {
        let grey = (255 * (100 - u32::from(table.shade)) / 100) as u8;
        Color::Rgb(Rgb::from_bytes([grey; 3]))
    } else {
        Color::Auto
    };
    let cell = Cell {
        width: length(table.width(from, span)),
        join: match byte(2) & 0x80 != 0 {
            true => CellJoin::WithAbove,
            false if byte(3) > 1 => CellJoin::First,
            false => CellJoin::None,
        },
        borders: Sides {
            top: border(first),
            left: border(first >> 3),
            bottom: border(first >> 8),
            right: border(last >> 11),
        },
        fill,
        align: match byte(0) >> 2 & 3 {
            1 => VerticalAlign::Bottom,
            2 => VerticalAlign::Middle,
            _ => VerticalAlign::Top,
        },
        blocks: Vec::new(),
    };
    frame.start_cell(from, cell);
    let own = word(data, 8).filter(|_| byte(0) & 2 != 0);
    (own.unwrap_or(attributes), if byte(0) & 1 != 0 { byte(10) & 7 } else { place })
}

/// A line of a cell, by its number in the lowest three bits.
fn border(style: u16) -> Option<Border> {
    let (kind, width) = match style & 7 {
        1 => (BorderKind::Single, 16),
        2 => (BorderKind::Double, 16),
        3 => (BorderKind::Dashed, 16),
        4 => (BorderKind::Dotted, 16),
        5 => (BorderKind::Single, 60),
        6 => (BorderKind::Single, 120),
        _ => return None,
    };
    Some(Border { kind, width: length(width), color: Color::Auto })
}
