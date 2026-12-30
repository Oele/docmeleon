//! The fonts of the classic Macintosh, to which Apple gave numbers, and what their codes show.

use crate::charset;

/// The first of those with a name is the one to write.
const FONTS: [(u16, &str); 24] = [
    (0, "Chicago"),
    (3, "Geneva"),
    // The font for documents: Geneva on every Macintosh of the time.
    (1, "Geneva"),
    (2, "New York"),
    (4, "Monaco"),
    (5, "Venice"),
    (6, "London"),
    (7, "Athens"),
    (8, "San Francisco"),
    (9, "Toronto"),
    (11, "Cairo"),
    (12, "Los Angeles"),
    (13, "Zapf Dingbats"),
    (14, "Bookman"),
    (15, "N Helvetica Narrow"),
    (16, "Palatino"),
    (18, "Zapf Chancery"),
    (20, "Times"),
    (21, "Helvetica"),
    (22, "Courier"),
    (23, "Symbol"),
    (24, "Taliesin"),
    (33, "Avant Garde"),
    (34, "New Century Schlbk"),
];

/// Fonts of today with the measures of one of those.
const TODAY: [(&str, u16); 3] = [("Times New Roman", 20), ("Arial", 21), ("Courier New", 22)];

/// The number of Chicago, in which menus were.
pub const CHICAGO: u16 = 0;
/// The number of Geneva, in which documents began.
pub const GENEVA: u16 = 3;

/// What Chicago shows for the codes from 0x11 on, with which manuals wrote what keys to press.
pub const CHICAGO_SIGNS: [char; 4] = ['⌘', '✓', '◆', '\u{f8ff}'];

/// The set of characters that the text in a font is in, by its number: from 0x4000 on 512 numbers are for each script after the Roman
/// one. `None` for a script of which [`charset`] has no set.
pub fn page(number: u16) -> Option<u16> {
    let Some(script) = number.checked_sub(0x4000).map(|above| above / 512 + 1) else {
        return Some(charset::MAC_ROMAN);
    };
    Some(match script {
        1 => 932,
        2 => 950,
        3 => 949,
        // Arabic, Hebrew, Greek, Cyrillic.
        4..=7 => 10_000 + script,
        25 => 936,
        // Central Europe.
        29 => 10_029,
        _ => return None,
    })
}

/// Whether every code of a font is a sign of its own.
pub fn has_signs(number: u16) -> bool {
    matches!(number, 13 | 23)
}

/// Whether all letters of a font are as wide.
pub fn is_monospaced(number: u16) -> bool {
    matches!(number, 4 | 22)
}

/// The name of a font.
pub fn name(number: u16) -> Option<&'static str> {
    FONTS.iter().find(|font| font.0 == number).map(|font| font.1)
}

/// The number of a font, and whether it is the font itself and not one that looks like it.
pub fn number(name: &str) -> Option<(u16, bool)> {
    let own = FONTS.iter().find(|font| font.1.eq_ignore_ascii_case(name)).map(|font| (font.0, true));
    own.or_else(|| TODAY.iter().find(|font| font.0.eq_ignore_ascii_case(name)).map(|font| (font.1, false)))
}

/// What stands for a character in the text of an old Macintosh.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Code {
    /// The character itself.
    Byte(u8),
    /// One that is nearly the same, or was another sign then.
    Nearly(u8),
    /// It is not there: a place to part a word, or what only changes the character before it.
    Nothing,
    /// There is none for it.
    Unknown,
}

/// The code of a character in the font with this number.
pub fn code(c: char, font: u16) -> Code {
    match c {
        '\u{f021}'..='\u{f0ff}' if has_signs(font) => return Code::Byte(c as u8),
        // It has the code that was another sign then.
        '€' => return charset::mac_roman(c).map_or(Code::Unknown, Code::Nearly),
        _ => {}
    }
    if font == CHICAGO
        && let Some(at) = CHICAGO_SIGNS.iter().position(|&sign| sign == c)
    {
        return Code::Byte(0x11 + at as u8);
    }
    match (charset::mac_roman(c), c) {
        (Some(byte), _) => Code::Byte(byte),
        (
            None,
            '\u{ad}'
            | '\u{300}'..='\u{36f}'
            | '\u{200b}'..='\u{200f}'
            | '\u{fe00}'..='\u{fe0f}'
            | '\u{1f3fb}'..='\u{1f3ff}',
        ) => Code::Nothing,
        _ if c.is_control() => Code::Nothing,
        _ => nearly(c).map_or(Code::Unknown, Code::Nearly),
    }
}

/// The letters of U+0100 to U+017F without what is above, below or through them.
const LETTERS: &[u8; 128] = b"AaAaAaCcCcCcCcDdDdEeEeEeEeEeGgGgGgGgHhHhIiIiIiIiIi??JjKkkLlLlLlLlLl\
    NnNnNn?NnOoOoOo??RrRrRrSsSsSsSsTtTtTtUuUuUuUuUuUuWwYyYZzZzZzs";

/// What reads the same for a character that Mac OS Roman does not have.
fn nearly(c: char) -> Option<u8> {
    Some(match c {
        '\u{100}'..='\u{17f}' => Some(LETTERS[c as usize - 0x100]).filter(|&letter| letter != b'?')?,
        'Ý' => b'Y',
        'ý' => b'y',
        'Ð' => b'D',
        'ð' => b'd',
        '×' => b'x',
        '¦' => b'|',
        '¹' => b'1',
        '²' => b'2',
        '³' => b'3',
        'Ș' => b'S',
        'ș' => b's',
        'Ț' => b'T',
        'ț' => b't',
        '\u{2010}' | '\u{2011}' => b'-',
        // An en dash.
        '\u{2012}' | '\u{2212}' => 0xd0,
        // An em dash.
        '\u{2015}' => 0xd1,
        '\u{2002}'..='\u{200a}' | '\u{205f}' => b' ',
        '\u{202f}' => 0xca,
        '′' => b'\'',
        '″' => b'"',
        _ => return None,
    })
}

/// About how wide the letter of a byte of Mac OS Roman is, in thousandths of the size of the letters. No file says it, and a writer
/// has to have an idea of where lines and pages end.
pub fn rough_width(byte: u8, is_monospaced: bool, is_bold: bool) -> u32 {
    let width = match byte {
        _ if is_monospaced => 600,
        // Spaces, one of which stays at the end of a line.
        b' ' | 0xca => 330,
        b'i' | b'l' | b'.' | b',' | b':' | b';' | b'\'' | b'|' | b'!' | b'f' | b't' | b'I' | b'/' | b'j'
        | b'r' | b'(' | b')' | b'-' => 330,
        b'm' | b'w' | b'M' | b'W' | b'%' | b'@' => 850,
        b'A'..=b'Z' => 690,
        0..0x20 => 0,
        _ => 560,
    };
    width + if is_bold { 60 } else { 0 }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn characters_that_are_nearly_there() {
        let nearly = |text: &str| -> String {
            let code = |c| match code(c, GENEVA) {
                Code::Byte(byte) => byte,
                Code::Nearly(byte) => byte,
                Code::Nothing => b'_',
                Code::Unknown => b'?',
            };
            charset::mac_roman_text(&text.chars().map(code).collect::<Vec<_>>())
        };
        assert_eq!(nearly("Łódź, Őrség, žluťoučký, Iași"), "Lódz, Orség, zlutoucky, Iasi");
        assert_eq!(nearly("ĀĐğħıĳĸłŉŋőœřşŧůŵŷŸźſ"), "ADghı?kl?noœrstuwyŸzs");
        assert_eq!(nearly("5′ − 2‐3\u{200b}→"), "5' – 2-3_?");
    }

    #[test]
    fn numbers_and_names() {
        assert_eq!(
            (name(1), name(3), name(20), name(999)),
            (Some("Geneva"), Some("Geneva"), Some("Times"), None)
        );
        assert_eq!(
            (number("geneva"), number("Arial"), number("Foo")),
            (Some((3, true)), Some((21, false)), None)
        );
    }
}
