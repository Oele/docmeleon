//! Numbers and lengths as text, as style sheets have them: "0.5in".

use docmeleon_core::{Length, divide};

/// A number at the start of a text as a whole one and what it has to be divided by, and the text after it.
pub fn number(text: &str) -> Option<(i128, i128, &str)> {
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
pub fn length(text: &str) -> Option<Length> {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lengths() {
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
        assert!(length(&"9".repeat(100_000)).is_none());
        assert!(length(&format!("{}in", "9".repeat(1000))).is_some());
        assert_eq!(number("-1.50+x"), Some((-150, 100, "+x")));
    }
}
