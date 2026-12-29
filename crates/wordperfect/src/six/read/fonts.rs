//! What the packets say of fonts.

use std::sync::Arc;

use docmeleon_packing::wordperfect::{Version, text_of};
use docmeleon_text::FontFamily;

use crate::build::state::family;
use crate::packets as five;
use crate::six::packets::{number, words};

/// How heavy letters are at least that count as bold.
const BOLD: u8 = 128;
/// Of what a font is in general: without serifs, with them, both for script, and with all letters as wide.
const SANS_SERIF: u8 = 0x04;
const SERIF: u8 = 0x08;
const FIXED: u8 = 0x20;
/// What it is for.
const USE: u8 = 0x03;
const FOR_TITLES: u8 = 0x02;

/// The family of a font, and what it is of itself besides, as flags of WordPerfect 5.
pub(super) fn font(data: &[u8]) -> (Option<Arc<str>>, u8) {
    let byte = |at: usize| data.get(at).copied().unwrap_or(0);
    let mut flags = 0;
    for (bit, flag) in [(1, five::ITALIC), (2, five::OUTLINE), (4, five::SHADOW), (8, five::SMALL_CAPS)] {
        if byte(16) & bit != 0 {
            flags |= flag;
        }
    }
    let names = data.get(24..).unwrap_or_default();
    let names = &names[..names.len().min(number(data, 22) as usize)];
    let name = |data: &[u8]| -> String {
        words(data).map_while(|[character, set]| text_of(set, character, Version::Six)).collect()
    };
    let mut first = name(names);
    // Some printers have the family in two parts.
    let second = name(names.get(2 * words(names).count() + 2..).unwrap_or_default());
    if first == "Times New" && second == "Roman" {
        first.push_str(" Roman");
    }
    let mut is_bold = byte(15) >= BOLD;
    let mut words: Vec<&str> = first.split_whitespace().collect();
    while words.len() > 1 {
        match words[words.len() - 1] {
            "Regular" | "Normal" => {}
            "Medium" | "Roman" if words.contains(&"BT") => {}
            "Bold" => is_bold = true,
            "Italic" | "Oblique" => flags |= five::ITALIC,
            _ => break,
        }
        words.pop();
    }
    if is_bold {
        flags |= five::DEMI_BOLD;
    }
    let name = words.join(" ");
    let family = match &name[..] {
        // Some fonts have no name, and it says only of what kind they are.
        "" if byte(17) & FIXED != 0 => Some(Arc::from("Courier")),
        "" if byte(17) & SERIF != 0 => Some(Arc::from("Times")),
        "" if byte(17) & SANS_SERIF != 0 => Some(Arc::from("Helvetica")),
        "" => None,
        name => Some(family(name)),
    };
    (family, flags)
}

/// The family that it says that a font is of.
pub(super) fn family_of(data: &[u8]) -> FontFamily {
    let general = data.get(17).copied().unwrap_or(0);
    match general & (SANS_SERIF | SERIF) {
        _ if general & FIXED != 0 => FontFamily::Modern,
        SANS_SERIF => FontFamily::Swiss,
        SERIF => FontFamily::Roman,
        0 if general & USE == FOR_TITLES => FontFamily::Decorative,
        0 => FontFamily::Unknown,
        _ => FontFamily::Script,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_it_says_of_the_kind() {
        use FontFamily::*;
        for (general, family) in [
            (0x18, Roman),
            (0x08, Roman),
            (0x14, Swiss),
            (0x28, Modern),
            (0x24, Modern),
            (0x1c, Script),
            (0x12, Decorative),
            (0x13, Unknown),
            (0, Unknown),
        ] {
            let mut data = vec![0; 24];
            data[17] = general;
            assert_eq!(family_of(&data), family, "{general:x}");
        }
        assert_eq!(family_of(&[]), Unknown);
    }

    #[test]
    fn families_and_looks() {
        let font = |names: &str, weight: u8, general: u8| {
            let mut data = vec![0; 24];
            (data[15], data[17], data[22]) = (weight, general, 2 * names.len() as u8);
            data.extend(names.bytes().flat_map(|byte| [byte, 0]));
            let (name, flags) = super::font(&data);
            (name.as_deref().unwrap_or_default().to_owned(), flags)
        };
        for (names, weight, expected, flags) in [
            ("Times New Roman Regular\0\0", 90, "Times New Roman", 0),
            ("Times New\0Roman\0TT\0", 96, "Times New Roman", 0),
            ("Times\0Roman\0", 96, "Times", 0),
            ("Arial Bold Italic\0", 160, "Arial", five::DEMI_BOLD | five::ITALIC),
            ("Futura Bold\0", 0, "Futura", five::DEMI_BOLD),
            ("Arial Black Regular\0", 90, "Arial Black", 0),
            ("Futura Md BT Medium\0", 90, "Futura Md BT", 0),
            ("Courier 10 pitch\0", 96, "Courier", 0),
            ("Bold\0", 90, "Bold", 0),
        ] {
            assert_eq!(font(names, weight, 0), (expected.to_owned(), flags), "{names:?}");
        }
        assert_eq!(font("\0", 90, 0x28).0, "Courier");
        assert_eq!(super::font(&[]), (None, 0));
    }
}
