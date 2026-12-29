//! What the numbers in a file stand for: styles, fonts, colours and signs.

use docmeleon_core::Rgb;
use docmeleon_packing::mac_font;
use docmeleon_text::{CharProps, ParaProps, Position};

use crate::file::System;

/// The style of characters and of paragraphs that is no style.
pub(crate) const PLAIN_CHARS: u8 = 0;
pub(crate) const PLAIN_PARAS: u8 = 30;
/// The number of a footnote in the text.
pub(crate) const NOTE_NUMBER: u8 = 13;
/// The styles for headings.
const HEADINGS: std::ops::RangeInclusive<u8> = 88..=94;

/// The styles that have a name of their own, by their numbers.
const STYLES: [(u8, &str); 11] = [
    (0, "Character Standard"),
    (NOTE_NUMBER, "Footnote Reference"),
    (19, "Page Number"),
    (26, "Annotation Reference"),
    (27, "Line Draw"),
    (28, "Summary Info"),
    (29, "Line Number"),
    (PLAIN_PARAS, "Paragraph Standard"),
    (39, "Footnote Text"),
    (87, "Annotation Text"),
    (103, "Running Head"),
];

/// The styles of a kind that are numbered: how they are called, their first and last numbers, and which one the first is.
const NUMBERED: [(&str, u8, u8, u8); 8] = [
    ("Character ", 1, 12, 1),
    ("Character ", 14, 18, 13),
    ("Character ", 20, 25, 18),
    ("Paragraph ", 31, 38, 1),
    ("Paragraph ", 40, 86, 9),
    ("Heading Level ", 88, 94, 1),
    ("Index Level ", 95, 98, 1),
    ("Table Level ", 99, 102, 1),
];

/// The name of a style, as Word has it.
pub(crate) fn style(number: u8) -> String {
    if let Some((_, name)) = STYLES.iter().find(|style| style.0 == number) {
        return (*name).to_owned();
    }
    let numbered = NUMBERED.iter().find(|(_, first, last, _)| (*first..=*last).contains(&number));
    numbered.map_or_else(
        || format!("Style {number}"),
        |(name, first, _, from)| format!("{name}{}", number - first + from),
    )
}

/// The number of a style with this name, if Word has one.
pub(crate) fn style_number(name: &str) -> Option<u8> {
    if let Some((number, _)) = STYLES.iter().find(|style| style.1 == name) {
        return Some(*number);
    }
    NUMBERED.iter().find_map(|(start, first, last, from)| {
        let number: u8 = name.strip_prefix(start)?.parse().ok()?;
        number.checked_sub(*from).and_then(|n| n.checked_add(*first)).filter(|n| n <= last)
    })
}

/// The level of a style for headings, from 1.
pub(crate) fn heading(number: u8) -> Option<u8> {
    HEADINGS.contains(&number).then(|| number - HEADINGS.start() + 1)
}

/// What is known of how a style looks. The rest is in another file, but all style sheets start with this.
pub(crate) fn looks(number: u8) -> (CharProps, ParaProps) {
    let position = (number == NOTE_NUMBER).then_some(Position::Super);
    let chars = CharProps { position, ..CharProps::default() };
    (chars, ParaProps { outline_level: heading(number), ..ParaProps::default() })
}

/// The font whose letters are signs.
const SYMBOL: &str = "Symbol";

/// The fonts that stand for others, by the first of the numbers that they stand for.
const FONTS: [(u8, &str); 7] = [
    (0, "Courier New"),
    (8, "Arial"),
    (16, "Times New Roman"),
    (32, "Script"),
    (40, "Times New Roman"),
    (48, "Arial"),
    (56, SYMBOL),
];

/// The font with a number, and whether that is known.
pub(crate) fn font(system: System, number: u16) -> (&'static str, bool) {
    match system {
        System::Dos => dos_font(number as u8),
        System::Macintosh => mac_font::name(number).map_or(("New York", false), |name| (name, true)),
        // Atari's own were called Swiss, Dutch and Typewriter, which no computer has today. They are drawn after these. The first number is
        // that of the letters of the screen, which are all as wide.
        System::AtariSt => match number {
            1 => ("Courier", false),
            2 => ("Helvetica", true),
            14 => ("Times", true),
            15 => ("Courier", true),
            _ => ("Helvetica", false),
        },
    }
}

/// Whether the letters of a font are signs.
pub(crate) fn has_signs(system: System, number: u16) -> bool {
    match system {
        System::Dos => dos_font(number as u8).0 == SYMBOL,
        System::Macintosh => mac_font::has_signs(number),
        System::AtariSt => false,
    }
}

/// A font of the kind that a number says, and whether it is the first number with that font. Which font it was, only the printer driver of
/// Word knows, but drivers agree that the first eight are as wide as those of a typewriter, those after it have no serifs, and those
/// after that have.
fn dos_font(number: u8) -> (&'static str, bool) {
    let (_, name) = FONTS.iter().rev().find(|font| font.0 <= number).unwrap_or(&FONTS[0]);
    (name, FONTS.contains(&(number, name)) && !matches!(number, 40 | 48))
}

/// The number for a font with this name, and whether it is the one that [`dos_font`] gives for it.
pub(crate) fn font_number(name: &str) -> (u16, bool) {
    let known = FONTS.iter().find(|font| font.1.eq_ignore_ascii_case(name));
    if let Some((number, _)) = known {
        return ((*number).into(), true);
    }
    let name = name.to_ascii_lowercase();
    let has = |parts: &[&str]| parts.iter().any(|part| name.contains(part));
    let number = if has(&["courier", "mono", "console", "typewriter", "terminal", "fixed", "pica", "elite"]) {
        0
    } else if has(&["script", "chancery", "brush"]) {
        32
    } else if has(&["symbol", "dingbat"]) {
        56
    } else if has(&[
        "arial", "helv", "sans", "swiss", "verdana", "tahoma", "calibri", "geneva", "univers", "gothic",
        "chicago", "futura", "segoe",
    ]) {
        8
    } else {
        16
    };
    (number, false)
}

/// Black, which is no colour here, and the seven others.
const COLORS: [Rgb; 8] = [
    Rgb::BLACK,
    Rgb::from_bytes([255, 0, 0]),
    Rgb::from_bytes([0, 255, 0]),
    Rgb::from_bytes([0, 0, 255]),
    Rgb::from_bytes([128, 0, 128]),
    Rgb::from_bytes([255, 0, 255]),
    Rgb::from_bytes([255, 255, 0]),
    Rgb::WHITE,
];

pub(crate) fn color(number: u8) -> Rgb {
    COLORS[usize::from(number & 7)]
}

/// The nearest of the eight colours, and whether it is the same.
pub(crate) fn color_number(color: Rgb) -> (u8, bool) {
    let far = |other: &Rgb| {
        let parts = [(color.red, other.red), (color.green, other.green), (color.blue, other.blue)];
        parts.into_iter().map(|(a, b)| u64::from(a.abs_diff(b)).pow(2)).sum::<u64>()
    };
    let nearest = (0..8).min_by_key(|&n| far(&COLORS[usize::from(n)])).unwrap_or(0);
    (nearest, COLORS[usize::from(nearest)] == color)
}

/// Whether a character is one of the lines and blocks that text on a screen draws with.
pub(crate) fn draws(c: char) -> bool {
    matches!(c, '\u{2500}'..='\u{259f}')
}

/// What DOS shows for the codes below 32, which are letters where Word has no other meaning for them.
const SIGNS: &str = "\0☺☻♥♦♣♠•◘○◙♂♀♪♫☼►◄↕‼¶§▬↨↑↓→←∟↔▲▼";

pub(crate) fn sign(code: u8) -> Option<char> {
    match code {
        0 => None,
        0x7f => Some('⌂'),
        _ => SIGNS.chars().nth(code.into()),
    }
}

/// The code for a sign, if Word has no other meaning for it.
pub(crate) fn sign_code(c: char) -> Option<u8> {
    match c {
        '⌂' => Some(0x7f),
        '\0' => None,
        _ => {
            let code = SIGNS.chars().position(|sign| sign == c)? as u8;
            (!matches!(code, 9..=15 | 31)).then_some(code)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn there_and_back() {
        for number in 0..=103 {
            assert_eq!(style_number(&style(number)), Some(number), "{}", style(number));
        }
        assert_eq!([style(18), style(86), style(90)], ["Character 17", "Paragraph 55", "Heading Level 3"]);
        assert_eq!(["Paragraph 56", "Heading Level 8", "Paragraph 0", "Body"].map(style_number), [None; 4]);
        for number in 0..64 {
            let (name, is_first) = dos_font(number);
            assert_eq!(font_number(name), (FONTS.iter().find(|font| font.1 == name).unwrap().0.into(), true));
            assert_eq!(is_first, [0, 8, 16, 32, 56].contains(&number), "{number}");
        }
        assert_eq!([font_number("Helvetica"), font_number("Garamond")], [(8, false), (16, false)]);
        for number in 0..8 {
            assert_eq!(color_number(color(number)), (number, true));
        }
        assert_eq!(color_number(Rgb::from_bytes([200, 10, 0])), (1, false));
        assert_eq!([sign(21), sign(16), sign(0), sign(0x7f)], [Some('§'), Some('►'), None, Some('⌂')]);
        assert_eq!([sign_code('§'), sign_code('♫'), sign_code('a')], [Some(21), None, None]);
    }
}
