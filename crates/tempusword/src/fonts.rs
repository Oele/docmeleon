//! Fonts and letters. A file names its fonts as files: `TIMES10.TWF`, or `CENTURB.S11` for one that was made of a font of Signum.

use std::sync::Arc;

use docmeleon_core::How;
use docmeleon_packing::charset;

/// The family of a font that has no name, and its size.
const USUAL: (&str, u8) = ("Times New Roman", 10);
/// Families by what their files are called, with fonts of today that look like them, and whether they are the same but for the name.
const FAMILIES: [(&str, &str, bool); 13] = [
    ("TIMES", "Times New Roman", true),
    ("TW_TMR", "Times New Roman", true),
    ("SWISS7", "Arial", true),
    ("SWISS", "Arial", true),
    ("UNIVE", "Univers", true),
    ("GARCON", "Garamond", true),
    ("CENTUR", "Century Schoolbook", true),
    ("LGOTH", "Letter Gothic", true),
    ("FUTURA", "Futura", true),
    ("ROKWEL", "Rockwell", true),
    ("TW_", "Courier New", false),
    ("OCRTW", "Courier New", false),
    ("SERIF", "Times New Roman", false),
];
/// Fonts whose names do not tell their size, and what they are.
const SPECIAL: [(&str, &str, u8); 5] = [
    ("TW_12CPI", "Courier New", 10),
    ("INIT_WS", "Times New Roman", 18),
    ("WS12", "Times New Roman", 12),
    ("SYSTEM", "Courier New", 10),
    ("TW_WRITE", "Courier New", 10),
];
/// The font of signs that came with the program.
const SIGNS: &str = "TW_GRAF1";
/// What stands at its keys from 21 (hexadecimal) on.
const SIGNS_FROM: u8 = 0x21;
const SIGN_LETTERS: &str = "●◉◎○⊘→←↑↓⇨⇦⇧⇩⇢⇠⇡⇣↻↺■▣▣□☒✓✗";
/// Where the fonts of the program have other letters than the computer.
const OWN_FROM: u8 = 0xc2;
const OWN_LETTERS: &str = "„“‚‘‹›–×1";

/// A font as documents of today have it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Face {
    pub family: Arc<str>,
    /// In points.
    pub size: u8,
    pub is_bold: bool,
    pub is_italic: bool,
    pub has_small_capitals: bool,
    pub signs: Signs,
    /// What became of the font.
    pub how: Option<How>,
}

/// What stands at the keys of a font.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Signs {
    Letters,
    Known,
    /// Only the font knows them.
    Unknown,
}

impl Face {
    /// What a font is by the name of its file.
    pub(crate) fn of(name: &[u8]) -> Face {
        let name = String::from_utf8_lossy(name).trim().to_ascii_uppercase();
        let mut face = Face {
            family: USUAL.0.into(),
            size: USUAL.1,
            is_bold: false,
            is_italic: false,
            has_small_capitals: false,
            signs: Signs::Letters,
            how: Some(How::Replaced),
        };
        let (stem, ending) = name.split_once('.').unwrap_or((&name, ""));
        if stem.is_empty() {
            return face;
        }
        if stem == SIGNS {
            return Face { signs: Signs::Known, how: None, ..face };
        }
        if let Some((_, family, size)) = SPECIAL.into_iter().find(|(name, ..)| *name == stem) {
            return Face { family: family.into(), size, how: Some(How::Approximated), ..face };
        }
        // The size is in the name, before the letters for its variant, or in the ending.
        let is_digit = |c: char| c.is_ascii_digit();
        let letters = stem.trim_end_matches(is_digit).len();
        let (base, digits, variant) = match ending.strip_prefix('S').unwrap_or("") {
            "" => match stem.rfind(is_digit) {
                Some(last) => {
                    let first = stem[..last].trim_end_matches(is_digit).len();
                    (&stem[..first], &stem[first..=last], &stem[last + 1..])
                }
                None => (stem, "", ""),
            },
            digits => (&stem[..letters], digits, ""),
        };
        if let Some(size) = digits.parse().ok().filter(|size| (4..=72).contains(size)) {
            face.size = size;
        }
        let known = FAMILIES.into_iter().find(|(name, ..)| base.starts_with(name) || stem.starts_with(name));
        let variant = match known {
            Some((name, family, is_same)) => {
                face.family = family.into();
                face.how = (!is_same).then_some(How::Approximated);
                if variant.is_empty() { base.get(name.len()..).unwrap_or("") } else { variant }
            }
            None => {
                if base.starts_with("GRAPH") || base.starts_with("WINGBA") {
                    face.signs = Signs::Unknown;
                }
                face.family = if base.is_empty() { stem.into() } else { base.into() };
                variant
            }
        };
        for letter in variant.chars() {
            match letter {
                'B' | 'H' => face.is_bold = true,
                'I' | 'S' => face.is_italic = true,
                'K' => face.has_small_capitals = true,
                _ => face.how = face.how.or(Some(How::Approximated)),
            }
        }
        face
    }

    /// What stands at a key.
    pub(crate) fn letter(&self, byte: u8) -> char {
        let among = |letters: &str, from: u8| letters.chars().nth(usize::from(byte.checked_sub(from)?));
        match self.signs {
            Signs::Letters => among(OWN_LETTERS, OWN_FROM).unwrap_or_else(|| charset::atari_st(byte)),
            _ if byte == b' ' => ' ',
            Signs::Known => among(SIGN_LETTERS, SIGNS_FROM).unwrap_or(own(byte)),
            Signs::Unknown => own(byte),
        }
    }
}

/// A sign that only its font can show.
fn own(byte: u8) -> char {
    char::from_u32(0xf000 + u32::from(byte)).unwrap_or(charset::UNKNOWN)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_of_fonts() {
        let of = |name: &str| {
            let face = Face::of(name.as_bytes());
            (face.family.to_string(), face.size, face.is_bold, face.is_italic, face.how)
        };
        assert_eq!(of("TIMES10.TWF"), ("Times New Roman".into(), 10, false, false, None));
        assert_eq!(of("TIMES12I.TWF"), ("Times New Roman".into(), 12, false, true, None));
        assert_eq!(of("GARCONBI.S09"), ("Garamond".into(), 9, true, true, None));
        assert_eq!(of("ROKWEL11.E24"), ("Rockwell".into(), 11, false, false, None));
        assert_eq!(of("SWISS7.S14"), ("Arial".into(), 14, false, false, None));
        assert_eq!(of("INIT_WS.FNT").1, 18);
        assert_eq!(of(""), ("Times New Roman".into(), 10, false, false, Some(How::Replaced)));
        assert_eq!(of("HILFEN.TWF"), ("HILFEN".into(), 10, false, false, Some(How::Replaced)));
        assert_eq!(of("99999.TWF").1, 10);
    }

    #[test]
    fn letters_of_fonts() {
        let text = |name: &[u8], bytes: &[u8]| {
            let face = Face::of(name);
            bytes.iter().map(|&byte| face.letter(byte)).collect::<String>()
        };
        assert_eq!(text(b"TIMES10.TWF", b"a\x84\x9e\xc2\xc3\xc8"), "aäß„“–");
        assert_eq!(text(b"TW_GRAF1.TWF", b"!& :"), "●→ ✗");
        assert_eq!(text(b"GRAPH12A.TWF", b"A"), "\u{f041}");
    }
}
