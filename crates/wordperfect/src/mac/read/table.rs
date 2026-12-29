//! What the codes for tables say.

use docmeleon_core::{Color, Length, Rgb};
use docmeleon_text::*;

use super::state::{color, ink};
use super::{long, units};
use crate::build::state::length;
use crate::build::table::{Definition, TableColumn};

/// How long the code that starts a table is before its columns, and each of those.
const COLUMNS: usize = 96;
const COLUMN: usize = 10;
/// A point.
const POINT: Length = Length::points(1);
/// What stands for no colour.
const NO_FILL: Rgb = Rgb { red: 0xffff, green: 0xffff, blue: 0xfffe };

/// A line of a style that has a number. `None` for no line.
pub(super) fn line(style: u8, color: Rgb) -> Option<Border> {
    let (kind, width) = match style {
        0 => return None,
        1 => (BorderKind::Single, POINT.scaled(1, 4)),
        2..=5 => (BorderKind::Single, POINT.scaled(i64::from(style) - 1, 1)),
        6 => (BorderKind::Single, POINT.scaled(6, 1)),
        _ => (BorderKind::Double, POINT),
    };
    Some(Border { kind, width, color: ink(color) })
}

/// What is behind a cell.
pub(super) fn fill(data: &[u8], at: usize) -> Color {
    color(data, at).filter(|&color| color != NO_FILL).map_or(Color::Auto, Color::Rgb)
}

/// The table that a code starts.
pub(super) fn definition(data: &[u8]) -> Option<Definition> {
    let (head, columns) = data.split_at_checked(COLUMNS)?;
    let place = head[71] & 7;
    let measure = |at: usize| long(head, at).map_or(0, units);
    let padding = Sides { top: measure(76), left: measure(80), bottom: measure(84), right: measure(88) };
    let column = |column: &[u8; COLUMN]| TableColumn {
        width: long(column, 2).map_or(0, units).max(0),
        padding,
        ..TableColumn::default()
    };
    // The styles of the lines above, left, below and right, and then their colours.
    let of = |at: usize, i: usize| line(head[at + i], color(head, at + 4 + 6 * i).unwrap_or(Rgb::BLACK));
    let (outer, inner) = (|i| Some(of(8, i)), |i| of(36, i));
    Some(Definition {
        alignment: match place {
            1 => Alignment::Center,
            2 => Alignment::Right,
            _ => Alignment::Left,
        },
        left: if place == 4 { measure(72) } else { 0 },
        columns: columns.as_chunks().0.iter().take(head[95].into()).map(column).collect(),
        headings: head[94].into(),
        across: inner(0).or(inner(2)),
        down: inner(1).or(inner(3)),
        around: Sides { top: outer(0), left: outer(1), bottom: outer(2), right: outer(3) },
        // Black is what is there if nothing was chosen. Cells that are black say so themselves.
        fill: Some(fill(head, 64)).filter(|&fill| fill != Color::Rgb(Rgb::BLACK)).unwrap_or(Color::Auto),
        ..Definition::default()
    })
    .filter(|table| !table.columns.is_empty())
}

/// How high a row is.
pub(super) fn height(data: &[u8]) -> RowHeight {
    let height = length(long(data, 1).map_or(0, units).max(0));
    match data.first() {
        Some(1) => RowHeight::Exactly(height),
        Some(2) => RowHeight::AtLeast(height),
        _ => RowHeight::Auto,
    }
}
