//! Lengths, percents and colours as text.

use std::fmt::Write;

use docmeleon_core::{Color, Length, Rgb, Unit, divide};
use docmeleon_packing::units::number;

pub(crate) use docmeleon_packing::units::length;

/// Hundred percent, as percents are counted here: with six places behind the point, so that the length that it comes to is the same
/// again.
pub(crate) const HUNDRED: i64 = 100_000_000;

/// From which size on letters stand closer in pairs if they do so at any: the smallest that programs have for it.
pub(crate) const ANY_SIZE: Length = Length::new(1, Unit::HALF_POINT);

/// Percents; [`HUNDRED`] for 100.
pub(crate) fn percent(text: &str) -> Option<i64> {
    let (value, parts, unit) = number(text)?;
    (unit == "%").then(|| divide(value * i128::from(HUNDRED / 100), parts))
}

/// A whole number that is not negative.
pub(crate) fn whole(text: &str) -> Option<u32> {
    text.trim().parse().ok()
}

/// Whether a text says yes.
pub(crate) fn is_true(text: &str) -> bool {
    text.trim() == "true"
}

/// A colour: "#1e90ff", or none at all as `Auto`.
pub(crate) fn color(text: &str) -> Option<Color> {
    let text = text.trim();
    if text == "transparent" {
        return Some(Color::Auto);
    }
    let digits = text.strip_prefix('#').filter(|digits| digits.len() == 6 && digits.is_ascii())?;
    let number = u32::from_str_radix(digits, 16).ok()?;
    let [_, bytes @ ..] = number.to_be_bytes();
    Some(Color::Rgb(Rgb::from_bytes(bytes)))
}

/// A number of parts of 1, with as few places behind the point as say the same.
fn write_number(value: i64, one: i64, out: &mut String) {
    if value < 0 {
        out.push('-');
    }
    let (value, one) = (value.unsigned_abs(), one.unsigned_abs());
    let _ = write!(out, "{}", value / one);
    let mut rest = value % one;
    if rest > 0 {
        out.push('.');
    }
    while rest > 0 {
        rest *= 10;
        out.push(char::from(b'0' + (rest / one) as u8));
        rest %= one;
    }
}

/// A length in points.
pub(crate) fn write_length(length: Length, out: &mut String) {
    // Five places behind the point are finer than the smallest length.
    write_number(divide(i128::from(length.smallest()) * 100_000, 12_700), 100_000, out);
    out.push_str("pt");
}

/// A length in points.
pub(crate) fn length_text(length: Length) -> String {
    let mut out = String::new();
    write_length(length, &mut out);
    out
}

/// Percents.
pub(crate) fn percent_text(percent: i64) -> String {
    let mut out = String::new();
    write_number(percent, HUNDRED / 100, &mut out);
    out.push('%');
    out
}

/// "#1e90ff".
pub(crate) fn rgb_text(rgb: Rgb) -> String {
    let [red, green, blue] = rgb.to_bytes();
    format!("#{red:02x}{green:02x}{blue:02x}")
}

#[cfg(test)]
mod tests {
    use docmeleon_core::Unit;

    use super::*;

    #[test]
    fn lengths_come_back() {
        for n in [0, 1, -1, 7, 635, 12_699, 12_700, 1_234_567, -98_765_432_101, i64::MAX / 200_000] {
            let was = Length::from_smallest(n);
            assert_eq!(length(&length_text(was)), Some(was), "{}", length_text(was));
        }
        assert_eq!(length_text(Length::new(5, Unit::HALF_POINT)), "2.5pt");
        assert_eq!(length_text(Length::twips(-1)), "-0.05pt");
    }

    #[test]
    fn percents_and_colours() {
        assert_eq!(percent("33.5%"), Some(33_500_000));
        assert_eq!(percent("-8%").map(percent_text).as_deref(), Some("-8%"));
        assert_eq!(percent_text(HUNDRED / 3), "33.333333%");
        assert_eq!(percent("33"), None);
        let blue = Color::Rgb(Rgb::from_bytes([0x1e, 0x90, 0xff]));
        assert_eq!(color("#1E90ff"), Some(blue));
        assert_eq!(rgb_text(Rgb::from_bytes([0x1e, 0x90, 0xff])), "#1e90ff");
        assert_eq!(color("transparent"), Some(Color::Auto));
        for text in ["", "red", "#12345", "#12345g", "#é345"] {
            assert_eq!(color(text), None, "{text}");
        }
    }
}
