//! Fonts, which a file names by the numbers that Apple gave them.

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

/// Fonts of today with the measures of one that MacWrite knew.
const TODAY: [(&str, u16); 3] = [("Times New Roman", 20), ("Arial", 21), ("Courier New", 22)];

pub(crate) const CHICAGO: u16 = 0;
pub(crate) const GENEVA: u16 = 3;

/// What Chicago shows for the codes from 0x11 on, with which manuals wrote what keys to press.
pub(crate) const CHICAGO_SIGNS: [char; 4] = ['⌘', '✓', '◆', '\u{f8ff}'];

/// Whether every code of a font is a sign of its own.
pub(crate) fn has_signs(number: u16) -> bool {
    matches!(number, 13 | 23)
}

pub(crate) fn is_monospaced(number: u16) -> bool {
    matches!(number, 4 | 22)
}

/// The name of a font.
pub(crate) fn name(number: u16) -> Option<&'static str> {
    FONTS.iter().find(|font| font.0 == number).map(|font| font.1)
}

/// The number of a font, and whether it is the font itself and not one that looks like it.
pub(crate) fn number(name: &str) -> Option<(u16, bool)> {
    let own = FONTS.iter().find(|font| font.1.eq_ignore_ascii_case(name)).map(|font| (font.0, true));
    own.or_else(|| TODAY.iter().find(|font| font.0.eq_ignore_ascii_case(name)).map(|font| (font.1, false)))
}
