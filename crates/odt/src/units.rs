//! Lengths, percents and colours as text.

use std::fmt::Write;

use docmeleon_core::{Color, Length, Rgb, Unit, divide};

/// Hundred percent, as percents are counted here: with six places behind the point, so that the length that it comes to is the same
/// again.
pub(crate) const HUNDRED: i64 = 100_000_000;

/// From which size on letters stand closer in pairs if they do so at any: the smallest that programs have for it.
pub(crate) const ANY_SIZE: Length = Length::new(1, Unit::HALF_POINT);

/// A number at the start of a text as a whole one and what it has to be divided by, and the text after it.
fn number(text: &str) -> Option<(i128, i128, &str)> {
    let text = text.trim();
    let (sign, digits) = match text.strip_prefix('-') {
        Some(rest) => (-1, rest),
        None => (1, text.strip_prefix('+').unwrap_or(text)),
    };
    let (mut value, mut parts, mut has_digits, mut is_behind) = (0i128, 1i128, false, false);
    let mut end = digits.len();
    for (i, c) in digits.char_indices() {
        match c {
            '0'..='9' => {
                has_digits = true;
                // More digits than this change nothing that can be seen, or are more than any length has.
                if !is_behind {
                    value = (value * 10 + i128::from(c as u8 - b'0')).min(1 << 60);
                } else if parts < 1_000_000_000_000 {
                    value = value * 10 + i128::from(c as u8 - b'0');
                    parts *= 10;
                }
            }
            '.' if !is_behind => is_behind = true,
            _ => {
                end = i;
                break;
            }
        }
    }
    has_digits.then(|| (sign * value, parts, digits[end..].trim()))
}

/// A length with its unit.
pub(crate) fn length(text: &str) -> Option<Length> {
    let (value, parts, unit) = number(text)?;
    // So many of the unit go in so many inches.
    let (units, inches) = match unit {
        "in" | "inch" => (1, 1),
        "cm" => (254, 100),
        "mm" => (254, 10),
        "pt" => (72, 1),
        "pc" => (6, 1),
        "px" => (96, 1),
        "" if value == 0 => (1, 1),
        _ => return None,
    };
    Some(Length::from_smallest(divide(value * i128::from(Length::PER_INCH) * inches, parts * units)))
}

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
        for (text, expected) in [
            ("12pt", Length::points(12)),
            ("-0.5in", Length::twips(-720)),
            ("2.54cm", Length::points(72)),
            ("25.4mm", Length::points(72)),
            ("1pc", Length::points(12)),
            (" 96px ", Length::points(72)),
            (".5in", Length::points(36)),
            ("0", Length::ZERO),
            ("0.0000000000000000001in", Length::ZERO),
        ] {
            assert_eq!(length(text), Some(expected), "{text}");
        }
        for text in ["", "pt", "12", "1.5em", "-", "1..2pt", "9%"] {
            assert_eq!(length(text), None, "{text}");
        }
        for n in [0, 1, -1, 7, 635, 12_699, 12_700, 1_234_567, -98_765_432_101, i64::MAX / 200_000] {
            let was = Length::from_smallest(n);
            assert_eq!(length(&length_text(was)), Some(was), "{}", length_text(was));
        }
        assert_eq!(length_text(Length::new(5, Unit::HALF_POINT)), "2.5pt");
        assert_eq!(length_text(Length::twips(-1)), "-0.05pt");
        assert!(length(&"9".repeat(100_000)).is_none());
        assert!(length(&format!("{}in", "9".repeat(1000))).is_some());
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
