//! How letters look: attributes, what kinds of fonts there are, and languages.

use std::borrow::Cow;

use docmeleon_packing::signs::sign;
use docmeleon_text::{Font, FontFamily};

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
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Look {
    /// Parts of the names of its fonts, in small letters.
    names: &'static [&'static str],
    /// A number for the family.
    pub(crate) family: u8,
    pub(crate) looks: [u8; 11],
}

/// All letters are as wide in the first of these.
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

/// A look as that of Times, which WordPerfect takes then, but with this said of what kind of letters they are.
const fn like_times(kind: u8) -> Look {
    Look { names: &[], family: 142, looks: [0xf4, 0x1a, 0x5c, 0x12, 0x1a, 0x09, 0, 0, kind, 0, 0] }
}

const SCRIPT: Look = like_times(shape::SCRIPT);
const DECORATIVE: Look = like_times(shape::DECORATIVE);
const UNKNOWN: Look = like_times(0);

/// How a font looks: by its name, or else by what is known of it.
pub(crate) fn look_of(font: &Font) -> &'static Look {
    let name = font.name.to_lowercase();
    let by_name = KINDS.iter().find(|look| look.names.iter().any(|part| name.contains(part)));
    by_name.unwrap_or(match font.family {
        FontFamily::Modern => &KINDS[0],
        FontFamily::Swiss => &KINDS[1],
        FontFamily::Roman => &KINDS[3],
        FontFamily::Script => &SCRIPT,
        FontFamily::Decorative => &DECORATIVE,
        _ => &UNKNOWN,
    })
}

impl Look {
    /// Whether it goes by a font that is known by its name.
    pub(crate) fn is_named(&self) -> bool {
        !self.names.is_empty()
    }

    /// Whether all letters are as wide.
    pub(crate) fn is_typed(&self) -> bool {
        self.family == KINDS[0].family
    }
}

/// What WordPerfect 5 says of what kind of letters a font has: the lower byte of the first 16 bits, the upper one, and the 8 after them.
mod shape {
    pub(super) const CONNECTED: u8 = 1 << 1;
    pub(super) const DECORATIVE: u8 = 1 << 2;
    pub(super) const OLD_STYLE: u8 = 1 << 5;
    pub(super) const SCRIPT: u8 = 1 << 6;
    pub(super) const CUPPED: u8 = 1 << 7;
    /// Hairline, slab, transitional and triangular.
    pub(super) const SERIFS: u8 = 1 << 1 | 1 << 2 | 1 << 4 | 1 << 5;
    /// The strokes are as thick everywhere.
    pub(super) const UNIFORM: u8 = 1 << 4;
}

/// The family that WordPerfect 5 says that a font is of. It has a bit for each kind of serifs and none for a font without them:
/// strokes that are as thick everywhere and nothing of serifs is Helvetica and what is like it, in all files that we have.
pub(crate) fn family_of_shape(shape: [u8; 3], is_typed: bool) -> FontFamily {
    let [low, high, strokes] = shape;
    match shape {
        [0xff, 0xff, _] => FontFamily::Unknown,
        _ if is_typed => FontFamily::Modern,
        _ if low & (shape::SCRIPT | shape::CONNECTED) != 0 => FontFamily::Script,
        _ if low & shape::DECORATIVE != 0 => FontFamily::Decorative,
        _ if low & (shape::OLD_STYLE | shape::CUPPED) != 0 || high & shape::SERIFS != 0 => FontFamily::Roman,
        [0, 0, _] if strokes & shape::UNIFORM != 0 => FontFamily::Swiss,
        _ => FontFamily::Unknown,
    }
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

#[cfg(test)]
mod tests {
    use super::*;

    /// As the files of others have them, with the names of their fonts.
    #[test]
    fn what_shapes_tell() {
        use FontFamily::*;
        for (shape, is_typed, family) in [
            // Courier.
            ([0, 0x04, 0x11], true, Modern),
            // Times, Schoolbook, Palatino, Dutch and Bookman.
            ([0, 0x10, 0x20], false, Roman),
            ([0, 0x12, 0x20], false, Roman),
            ([0x80, 0x82, 0], false, Roman),
            ([0, 0x10, 0], false, Roman),
            ([0x80, 0x1a, 0x20], false, Roman),
            // Helvetica.
            ([0, 0, 0x10], false, Swiss),
            // Brush Script and Braggadocio.
            ([0x40, 0, 0], false, Script),
            ([0x04, 0, 0], false, Decorative),
            ([0; 3], false, Unknown),
            ([0xff; 3], false, Unknown),
        ] {
            assert_eq!(family_of_shape(shape, is_typed), family, "{shape:x?}");
        }
    }
}
