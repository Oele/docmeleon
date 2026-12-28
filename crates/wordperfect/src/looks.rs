//! How letters look: attributes, what kinds of fonts there are, and languages.

use std::borrow::Cow;

use docmeleon_packing::signs::sign;

/// A text in this font, with characters for the signs that only this font has at their places, as far as they are known.
pub(crate) fn with_signs<'a>(text: &'a str, font: &str) -> Cow<'a, str> {
    if text.contains(|c| ('\u{f000}'..='\u{f0ff}').contains(&c)) {
        Cow::Owned(text.chars().map(|c| sign(font, c).unwrap_or(c)).collect())
    } else {
        Cow::Borrowed(text)
    }
}

/// What stands for a character that WordPerfect does not have.
pub(crate) fn instead(c: char) -> &'static str {
    match c {
        '\u{2007}' | '\u{202f}' => "\u{a0}",
        '\t' | '\u{2000}'..='\u{200a}' | '\u{205f}' | '\u{3000}' => " ",
        // They say how what is beside them looks or which way it goes, and are not seen themselves.
        '\u{200c}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2060}'..='\u{206f}' => "",
        '\u{fe00}'..='\u{fe0f}' | '\u{feff}' => "",
        _ if c.is_control() => "",
        // The text with a question mark says that something is gone.
        _ => "?",
    }
}

/// Whether a character that WordPerfect has not can be another sign before an item of a list.
pub(crate) fn is_bullet(c: char) -> bool {
    !c.is_alphanumeric() && !c.is_control()
}

/// The attributes, by their numbers in codes.
pub(crate) const SUPERSCRIPT: u8 = 5;
pub(crate) const SUBSCRIPT: u8 = 6;
pub(crate) const OUTLINE: u8 = 7;
pub(crate) const ITALIC: u8 = 8;
pub(crate) const SHADOW: u8 = 9;
pub(crate) const DOUBLE_UNDERLINE: u8 = 11;
pub(crate) const BOLD: u8 = 12;
pub(crate) const STRIKEOUT: u8 = 13;
pub(crate) const UNDERLINE: u8 = 14;
pub(crate) const SMALL_CAPS: u8 = 15;
/// The bits of those that go on below an indent.
pub(crate) const UNDERLINES: u16 = 1 << UNDERLINE | 1 << DOUBLE_UNDERLINE;

/// What WordPerfect goes by when its printer does not have a font: how high the capitals, the small letters and the descenders are
/// in parts of its size, how far italics lean, and what kind of letters they are.
pub(crate) struct Look {
    /// Parts of the names of its fonts, in small letters.
    names: &'static [&'static str],
    /// A number for the family.
    pub(crate) family: u8,
    pub(crate) looks: [u8; 11],
}

/// All letters are as wide in the first of these; the last but one is for all fonts that have no name here.
const KINDS: [Look; 5] = [
    Look {
        names: &["courier", "mono", "consolas", "fixed", "typewriter", "menlo", "monaco", "terminal"],
        family: 201,
        looks: [0xfe, 0x15, 0x36, 0x10, 0x58, 0x07, 0, 0, 0, 0x04, 0x11],
    },
    Look {
        names: &[
            "helvetica",
            "arial",
            "swiss",
            "sans",
            "univers",
            "verdana",
            "geneva",
            "tahoma",
            "calibri",
            "chicago",
            "futura",
            "gothic",
        ],
        family: 177,
        looks: [0xe4, 0x1b, 0x32, 0x14, 0xbc, 0x07, 0, 0, 0, 0, 0x10],
    },
    Look {
        names: &["schoolbook"],
        family: 91,
        looks: [0x98, 0x1c, 0x1a, 0x13, 0xe0, 0x06, 0, 0, 0, 0x12, 0x20],
    },
    Look { names: &["times"], family: 142, looks: [0xf4, 0x1a, 0x5c, 0x12, 0x1a, 0x09, 0, 0, 0, 0x10, 0x20] },
    Look {
        names: &["palatino"],
        family: 188,
        looks: [0x58, 0x1b, 0x20, 0x12, 0xe6, 0x0a, 0, 0, 0x80, 0x82, 0],
    },
];

pub(crate) fn look_of(name: &str) -> &'static Look {
    let name = name.to_lowercase();
    KINDS.iter().find(|look| look.names.iter().any(|part| name.contains(part))).unwrap_or(&KINDS[3])
}

/// Whether all letters of a font are as wide.
pub(crate) fn is_typed(name: &str) -> bool {
    look_of(name).family == KINDS[0].family
}

/// WordPerfect's name for a language of today, and whether it is just that and not one that is like it.
pub(crate) fn language(name: &str, all: &[(&[u8; 2], &str)]) -> (Option<[u8; 2]>, bool) {
    if let Some((code, _)) = all.iter().find(|(_, known)| known.eq_ignore_ascii_case(name)) {
        return (Some(**code), true);
    }
    let first = |name: &str| name.split(['-', '_']).next().unwrap_or_default().to_ascii_lowercase();
    // The usual one comes first of those with the same start.
    let usual = [(b"US", "en"), (b"FR", "fr"), (b"DE", "de"), (b"PO", "pt"), (b"NO", "nn"), (b"NO", "no")];
    let name = first(name);
    let like = usual.iter().find(|(_, start)| *start == name).map(|(code, _)| **code);
    let like = like.or_else(|| all.iter().find(|(_, known)| first(known) == name).map(|(code, _)| **code));
    (like, false)
}
