//! What the format calls colours, languages and character sets.

use docmeleon_core::{Color, Rgb};
use docmeleon_packing::charset;

/// A colour. `lightness` is in hundredths: 0 is black, 100 is white and 50 the colour at its fullest; without it the name says it.
pub(crate) fn color(name: &str, lightness: Option<u32>) -> Option<Color> {
    let (base, own) = match name {
        "DEFAULT" => return Some(Color::Auto),
        "BLACK" => ("GRAY", 0),
        "WHITE" => ("GRAY", 100),
        _ => match (name.strip_prefix("DK"), name.strip_prefix("LT")) {
            (Some(base), _) => (base, 25),
            (_, Some(base)) => (base, 75),
            _ => (name, 50),
        },
    };
    let has = match base {
        "GRAY" => [None; 3],
        "RED" => [true, false, false].map(Some),
        "GREEN" => [false, true, false].map(Some),
        "BLUE" => [false, false, true].map(Some),
        "CYAN" => [false, true, true].map(Some),
        "MAGENTA" => [true, false, true].map(Some),
        "YELLOW" => [true, true, false].map(Some),
        _ => return None,
    };
    let light = lightness.unwrap_or(own).min(100);
    // In hundredths of what a screen can.
    let part = |has: Option<bool>| match has {
        None => light,
        Some(true) => (2 * light).min(100),
        Some(false) => (2 * light).saturating_sub(100),
    };
    Some(Color::Rgb(Rgb::from_bytes(has.map(|has| ((part(has) * 255 + 50) / 100) as u8))))
}

/// The numbers that the format has for languages, and the names of today.
const LANGUAGES: [(u8, &str); 23] = [
    (0x01, "da"),
    (0x02, "nl"),
    (0x03, "en"),
    (0x05, "fi"),
    (0x06, "fr"),
    (0x07, "de"),
    (0x0a, "it"),
    (0x0b, "nb"),
    (0x0c, "pt"),
    (0x0d, "es"),
    (0x0f, "sv"),
    (0x17, "hr"),
    (0x18, "cs"),
    (0x1e, "hu"),
    (0x28, "pl"),
    (0x2e, "sl"),
    (0x2f, "tr"),
    (0x3d, "ru"),
    (0x3e, "sr-Cyrl"),
    (0x40, "uk"),
    (0x42, "ar"),
    (0x49, "el"),
    (0x4a, "he"),
];

/// The same for countries. They are in the order of the alphabet.
const COUNTRIES: [(u8, &str); 31] = [
    (0x0a, "AT"),
    (0x11, "BE"),
    (0x18, "BR"),
    (0x1f, "CA"),
    (0x2a, "HR"),
    (0x2c, "CY"),
    (0x2d, "CZ"),
    (0x2e, "DK"),
    (0x39, "FI"),
    (0x3a, "FR"),
    (0x3e, "DE"),
    (0x40, "GR"),
    (0x48, "HU"),
    (0x4f, "IL"),
    (0x50, "IT"),
    (0x69, "MX"),
    (0x73, "NL"),
    (0x79, "NO"),
    (0x81, "PL"),
    (0x82, "PT"),
    (0x85, "RU"),
    (0x8f, "SI"),
    (0x92, "ZA"),
    (0x94, "ES"),
    (0x9c, "SE"),
    (0x9d, "CH"),
    (0xa7, "TR"),
    (0xab, "UA"),
    (0xad, "GB"),
    (0xae, "US"),
    (0xb7, "RS"),
];

/// A language as a file has it: its country, its character set, itself and a number for its kind.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Language {
    country: u8,
    pub(crate) set: u8,
    number: u8,
}

impl Language {
    /// From "0xae160304". `0x0` stands for none.
    pub(crate) fn parse(word: &str) -> Option<Language> {
        let digits = word.strip_prefix("0x").filter(|digits| digits.len() <= 8)?;
        let [_, number, set, country] = u32::from_str_radix(digits, 16).ok()?.to_le_bytes();
        Some(Language { country, set, number })
    }

    /// Whether it stands for no language at all.
    pub(crate) fn is_none(self) -> bool {
        self.number == 0xff
    }

    /// Its name, "pt-BR", if it is known.
    pub(crate) fn name(self) -> Option<String> {
        let of = |table: &[(u8, &'static str)], number| {
            table.iter().find(|known| known.0 == number).map(|known| known.1)
        };
        let language = of(&LANGUAGES, self.number)?;
        Some(
            of(&COUNTRIES, self.country)
                .map_or(language.to_owned(), |country| format!("{language}-{country}")),
        )
    }
}

/// The set of a font with signs in place of letters.
const SIGNS: [u8; 2] = [10, 29];
/// Fonts of the program that have letters, and that a file once says to have signs.
const FONTS_WITH_LETTERS: [&str; 3] = ["TimelT", "CouriM", "NimbuSanL"];

/// Whether a font with this name and set has signs in place of letters.
pub(crate) fn has_signs(font: &str, set: u8) -> bool {
    SIGNS.contains(&set) && !FONTS_WITH_LETTERS.iter().any(|name| font.starts_with(name))
}

/// The code page of Windows for a character set of letters.
pub(crate) fn code_page(set: u8) -> Option<u16> {
    Some(match set {
        1 | 22 => charset::WINDOWS_WEST,
        23 => 1250,
        24 => 1251,
        25 => 1253,
        26 => 1254,
        8 | 27 => 1255,
        28 | 30 => 1256,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colors() {
        let bytes = |name, light| match color(name, light) {
            Some(Color::Rgb(rgb)) => rgb.to_bytes(),
            other => panic!("{other:?}"),
        };
        assert_eq!(bytes("RED", None), [255, 0, 0]);
        assert_eq!(bytes("DKYELLOW", None), [128, 128, 0]);
        assert_eq!(bytes("LTGRAY", None), [191; 3]);
        assert_eq!(bytes("BLACK", Some(0)), [0; 3]);
        assert_eq!(bytes("BLACK", Some(100)), [255; 3]);
        assert_eq!(bytes("YELLOW", Some(80)), [255, 255, 153]);
        assert_eq!(color("DEFAULT", Some(50)), Some(Color::Auto));
        assert_eq!(color("PINK", None), None);
    }

    #[test]
    fn languages() {
        let name = |word| Language::parse(word).and_then(Language::name);
        assert_eq!(name("0xae160304").as_deref(), Some("en-US"));
        assert_eq!(name("0x4f1b4a00").as_deref(), Some("he-IL"));
        assert_eq!(name("0xbf1e4200").as_deref(), Some("ar"));
        assert_eq!(name("0xae16fe04"), None);
        assert_eq!(Language::parse("0xae16030404"), None);
        assert_eq!(Language::parse("x"), None);
    }
}
