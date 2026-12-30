//! What letters and lines look like, as far as both formats say it in the same way.

use docmeleon_core::{Color, Length, Rgb, Unit};
use docmeleon_text::{Border, BorderKind, Strike, Underline};

/// The older files measure in fortieths of a millimetre.
pub(crate) const FORTIETH: Unit = Unit::per_inch(1016);
/// The newer ones in hundredths.
pub(crate) const HUNDREDTH: Unit = Unit::per_inch(2540);

/// The size of letters. They are given in points to the user, and rounded to the unit of the file.
pub(crate) fn size(n: u32, unit: Unit) -> Length {
    let exact = Length::new(i64::from(n), unit);
    let halves = Length::new(exact.in_units(Unit::HALF_POINT), Unit::HALF_POINT);
    let off = (halves - exact).smallest().abs();
    if off <= Length::new(9, Unit::per_inch(7200)).smallest() { halves } else { exact }
}

/// The colours that have a number.
pub(crate) fn color(number: u8) -> Color {
    let parts = match number {
        1 => [0xff, 0xff, 0],
        2 => [0, 0xff, 0xff],
        3 => [0, 0xff, 0],
        4 => [0xff, 0, 0xff],
        5 => [0xff, 0, 0],
        6 => [0, 0, 0xff],
        // The colour of the paper.
        7 => [0xff; 3],
        _ => return Color::Auto,
    };
    Color::Rgb(Rgb::from_bytes(parts))
}

/// A line of a table: one of the kinds that have a number, of which 0 is none.
pub(crate) fn border(kind: u8, color: Color) -> Option<Border> {
    let (kind, eighths) = match kind {
        0 => return None,
        1 => (BorderKind::Single, 4),
        2 => (BorderKind::Single, 8),
        4 => (BorderKind::Dotted, 4),
        5 | 6 => (BorderKind::Dotted, 8),
        7 => (BorderKind::Double, 4),
        _ => (BorderKind::Single, 12),
    };
    Some(Border { kind, width: Length::new(eighths, Unit::per_inch(576)), color })
}

/// A line below letters.
pub(crate) fn underline(kind: u8) -> Underline {
    match kind {
        0 => Underline::None,
        1 => Underline::Single,
        4..=6 => Underline::Dotted,
        7 => Underline::Double,
        _ => Underline::Thick,
    }
}

pub(crate) const fn strike(is_struck: bool) -> Strike {
    if is_struck { Strike::Single } else { Strike::None }
}
