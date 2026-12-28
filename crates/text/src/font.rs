//! What is known of a font beside its name. It is for places where the font is not there, so that a program can take one like it.

use std::collections::HashMap;
use std::sync::Arc;

use crate::Document;

/// What a document says of a font.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Font {
    /// Its name, as text has it.
    pub name: Arc<str>,
    /// What its letters are like.
    pub family: FontFamily,
    /// Whether all its letters are as wide as each other.
    pub is_fixed: Option<bool>,
    /// The name of a font that can take its place.
    pub other: Option<Arc<str>>,
}

/// What the letters of a font are like, as Windows has it and today's formats after it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum FontFamily {
    /// Nobody says.
    #[default]
    Unknown,
    /// Strokes of more than one width, with serifs: Times.
    Roman,
    /// Strokes of more than one width, without serifs: Helvetica.
    Swiss,
    /// Strokes of one width, as on a typewriter: Courier.
    Modern,
    /// Like handwriting.
    Script,
    /// For titles, or with signs.
    Decorative,
}

/// Parts of names of fonts, in small letters, by the family that they tell of. What comes first counts.
const NAMES: [(FontFamily, &[&str]); 4] = [
    (FontFamily::Script, &["script", "chancery", "handwriting", "comic sans", "zapfino", "corsiva"]),
    (
        FontFamily::Modern,
        &[
            "courier",
            "console",
            "consolas",
            "typewriter",
            "terminal",
            "fixed",
            "monaco",
            "menlo",
            "letter gothic",
            "line printer",
            "lineprinter",
        ],
    ),
    (
        FontFamily::Swiss,
        &[
            "arial",
            "helv",
            "sans",
            "swiss",
            "verdana",
            "tahoma",
            "calibri",
            "geneva",
            "univers",
            "chicago",
            "trebuchet",
            "segoe",
            "franklin",
            "futura",
            "century gothic",
            "avant garde",
        ],
    ),
    (
        FontFamily::Roman,
        &[
            "times",
            "tms",
            "roman",
            "serif",
            "georgia",
            "garamond",
            "bookman",
            "palatino",
            "schlbk",
            "schoolbook",
            "cambria",
            "constantia",
            "new york",
            "antiqua",
            "baskerville",
            "bodoni",
            "caslon",
            "goudy",
        ],
    ),
];

/// The families in the order of their numbers in Windows, and what RTF and the formats in XML call them.
const FAMILIES: [(FontFamily, &str); 5] = [
    (FontFamily::Roman, "roman"),
    (FontFamily::Swiss, "swiss"),
    (FontFamily::Modern, "modern"),
    (FontFamily::Script, "script"),
    (FontFamily::Decorative, "decorative"),
];

impl FontFamily {
    /// The family by the number that Windows has for it, from 1 on.
    pub fn from_windows(number: u8) -> FontFamily {
        let at = usize::from(number).checked_sub(1);
        at.and_then(|at| FAMILIES.get(at)).map_or(FontFamily::Unknown, |(family, _)| *family)
    }

    /// Its number in Windows; 0 if it is unknown.
    pub fn to_windows(self) -> u8 {
        FAMILIES.iter().position(|(family, _)| *family == self).map_or(0, |at| at as u8 + 1)
    }

    /// The family by the word that .docx and OpenDocument have for it, such as "swiss".
    pub fn from_word(word: &str) -> FontFamily {
        FAMILIES.iter().find(|(_, own)| *own == word).map_or(FontFamily::Unknown, |(family, _)| *family)
    }

    /// The word for it, if it is known.
    pub fn to_word(self) -> Option<&'static str> {
        FAMILIES.iter().find(|(family, _)| *family == self).map(|(_, word)| *word)
    }
}

impl Font {
    /// Whether anything is said of the font but its name.
    pub fn is_known(&self) -> bool {
        self.family != FontFamily::Unknown || self.is_fixed.is_some() || self.other.is_some()
    }

    /// Whether more is said of the font than its name tells, so that a document has it among its fonts.
    pub fn says_more(&self) -> bool {
        self.is_known() && *self != Font::by_name(&self.name)
    }

    /// What the name of a font tells by itself.
    pub fn by_name(name: &str) -> Font {
        let small = name.to_ascii_lowercase();
        let is_mono = || small.split(|c: char| !c.is_alphanumeric()).any(|word| word == "mono");
        let family = if is_mono() {
            FontFamily::Modern
        } else {
            let of = |parts: &[&str]| parts.iter().any(|part| small.contains(part));
            NAMES.iter().find(|(_, parts)| of(parts)).map_or(FontFamily::Unknown, |(family, _)| *family)
        };
        let is_fixed = (family != FontFamily::Unknown).then_some(family == FontFamily::Modern);
        Font { name: name.into(), family, is_fixed, other: None }
    }
}

/// The fonts of a document by their names.
#[derive(Clone, Debug, Default)]
pub struct KnownFonts<'a>(HashMap<&'a str, &'a Font>);

impl KnownFonts<'_> {
    /// What is known of a font: what the document says of it, and for the rest what its name does.
    pub fn get(&self, name: &str) -> Font {
        let by_name = Font::by_name(name);
        let Some(&own) = self.0.get(name) else { return by_name };
        let is_said = own.family != FontFamily::Unknown;
        Font {
            family: if is_said { own.family } else { by_name.family },
            is_fixed: own.is_fixed.or(by_name.is_fixed.filter(|_| !is_said)),
            other: own.other.clone(),
            ..by_name
        }
    }
}

impl Document {
    /// The fonts of the document by their names. Of two with the same name the first counts.
    pub fn known_fonts(&self) -> KnownFonts<'_> {
        let mut known = HashMap::with_capacity(self.fonts.len());
        for font in &self.fonts {
            known.entry(&*font.name).or_insert(font);
        }
        KnownFonts(known)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fonts_by_their_names() {
        use FontFamily::*;
        let names = [
            ("Times New Roman", Roman, Some(false)),
            ("Tms Rmn", Roman, Some(false)),
            ("Calibri", Swiss, Some(false)),
            ("MS Sans Serif", Swiss, Some(false)),
            ("Courier New", Modern, Some(true)),
            ("DejaVu Sans Mono", Modern, Some(true)),
            ("Monotype Corsiva", Script, Some(false)),
            ("Comic Sans MS", Script, Some(false)),
            ("7 Up", Unknown, None),
        ];
        for (name, family, is_fixed) in names {
            let font = Font::by_name(name);
            assert_eq!((font.family, font.is_fixed), (family, is_fixed), "{name}");
        }
    }

    #[test]
    fn families_there_and_back() {
        for number in 0..=5 {
            let family = FontFamily::from_windows(number);
            assert_eq!(family.to_windows(), number);
            assert_eq!(family.to_word().map(FontFamily::from_word), (number > 0).then_some(family));
        }
        assert_eq!((FontFamily::from_windows(6), FontFamily::from_word("auto")), Default::default());
    }

    #[test]
    fn a_document_knows_better() {
        let font = |name: &str, family, is_fixed| Font { name: name.into(), family, is_fixed, other: None };
        let fonts = vec![
            font("Courier", FontFamily::Unknown, Some(false)),
            font("Times", FontFamily::Swiss, None),
            font("Times", FontFamily::Script, None),
        ];
        let document = Document { fonts, ..Document::default() };
        let known = document.known_fonts();
        assert_eq!(known.get("Courier"), font("Courier", FontFamily::Modern, Some(false)));
        assert_eq!(known.get("Times"), font("Times", FontFamily::Swiss, None));
        assert_eq!(known.get("Arial"), Font::by_name("Arial"));
    }
}
