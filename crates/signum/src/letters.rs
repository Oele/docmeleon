//! What the letters of the fonts are. A document has them by their places in a font, and a file does not say what is there.

use docmeleon_packing::charset;

/// The hyphen that the program puts where it parts a word. In the fonts it is a hyphen with a small t.
pub(crate) const PARTED: char = '\u{ad}';
/// Where the letters of fonts with signs are.
const SIGNS: u32 = 0xf000;

/// Places 0x20 to 0x7f of nearly all fonts. A blank in these tables is a place whose letter is not known.
const USUAL: &str =
    "§!\"#$%&'()*+,-./0123456789:;<=>?üABCDEFGHIJKLMNOPQRSTUVWXYZöÜä^–`abcdefghijklmnopqrstuvwxyzÖ|Ä\u{ad}ß";
/// The same places of fonts in which the letters are as on the keys of a German Atari.
const OF_KEYS: &str =
    "§!\"'$%^=*(Ää,/.&0123456789»«Ü)|–öABCDEFGHIJKLMNOPQRSTUVWXZY;Ö'ß?+abcdefghijklmnopqrstuvwxzy:#ü\u{ad}-";
const RUSSIAN: &str =
    "21I)345!78Ъъбёю6?§№-/\":,.—ЮБ«9»0хФИСВУАПРШОЛДЬТЩЗЙКЫЕГМЦЧЯНжХэ(Ё=фисвуапршолдьтщзйкыегмцчянЖ'Э\u{ad}%";
const PHONETIC: &str =
    "   #   ˈ() þ,-. 0123456789:;< >?θɑ ç ɛɟʒʰɪɣ ɫɱŋɒɔɜʀʃ ʊʌʍχʏ øðæ^_ˌabcdefghijklmnopərstuvwxyzœ|Æ\u{ad}β";
const MATHS: &str =
    " |‖ ⋀⋃⋂ ()*+ -·/≡|‖∨∧∪∩/(): ≤=≥ \\∀⊃ℂΔ∃   ∫  Φ ℕ⊥∏ℚℝ∑⊤ ⊂√× ℤ[\\] – ∀⊃ ∂∃   ∫    ∇⊥∏∈ ∑⊤∞⊂√×  [≈]~ ";
const UNKNOWN: &str = "";

/// Places 0x01 to 0x1f, by how the names of fonts begin. The last one is for all others.
const LOW: [(&[&str], &str); 11] = [
    (&["ANTIKRO", "MODERN"], "{}    ↓ ← → ↑ []<>0123456789   "),
    (&["GROTFE", "PRIS_"], "{}            []<> ✉          ☎"),
    (&["GROT"], "{}   ✉        []<>0123456789  ☎"),
    (&["ROKWEL"], "ùúûç∷èéêàáâòóô()/×0123456789+-,"),
    (&["COMO", "NEW_YORK", "YUPPIE"], "              ()/*0123456789+-."),
    (&["CHRIS"], "⇨⇦            ()/×0123456789+-_"),
    (&["ANTIQUA"], "{},'©●■◆áéO789[]„”0123456789+-."),
    (&["RUSS_", "R_"], "{}£&©♖♕♔´КV ЖX[]„*©♙♘♗´к  жI+$☎"),
    (&["PHONETIK"], "{}ˉ˘· ʁɥ ˜ ˋˊˆ[]/*ːɹɾɲ˳ʔ   ˇ+- "),
    (&["MATHEM"], "⟨⟩{}          ⟨⟩{}             "),
    (&["ANTRO", "RIESEN"], UNKNOWN),
];
const LOW_USUAL: &str = "{}            []<>0123456789   ";
/// Fonts that have signs, lines and pieces of pictures where others have letters.
const WITH_SIGNS: [&str; 9] =
    ["GRAPH", "PICTURE", "CHEMIE", "ZUSATZ", "GRIECH", "HIRAKANA", "KATAKANA", "HEBR", "LORES"];

/// A font of a document.
#[derive(Clone, Debug)]
pub(crate) struct Font {
    pub name: String,
    /// What is at its places.
    letters: [Option<char>; 128],
}

impl Font {
    /// `is_of_keys` says that its letters are as on the keys, if it is one of the fonts that can have them so.
    pub(crate) fn new(name: &[u8], is_of_keys: bool) -> Font {
        let name: String =
            name.iter().map(|&byte| charset::atari_st(byte)).filter(|letter| !letter.is_control()).collect();
        let name = name.trim().to_owned();
        let begins = |begin: &&str| name.starts_with(*begin);
        let has_signs = WITH_SIGNS.iter().any(begins);
        let high = match name.as_str() {
            _ if has_signs => UNKNOWN,
            _ if begins(&"RUSS_") || begins(&"R_") => RUSSIAN,
            _ if begins(&"PHONETIK") => PHONETIC,
            _ if begins(&"MATHEM") => MATHS,
            _ if is_of_keys => OF_KEYS,
            _ => USUAL,
        };
        let low = match LOW.iter().find(|(names, _)| names.iter().any(begins)) {
            _ if has_signs => UNKNOWN,
            Some((_, low)) => low,
            None => LOW_USUAL,
        };
        let mut letters = [None; 128];
        for (from, table) in [(0x01, low), (0x20, high)] {
            for (place, letter) in letters[from..].iter_mut().zip(table.chars()) {
                *place = Some(letter).filter(|&letter| letter != ' ');
            }
        }
        Font { name, letters }
    }

    /// The letter at a place of the font, if that is known.
    pub(crate) fn letter(&self, code: u8) -> Option<char> {
        self.letters.get(usize::from(code)).copied().flatten()
    }
}

/// What stands in the text for a letter that is not known: one that only its font can show.
pub(crate) fn sign(code: u8) -> char {
    char::from_u32(SIGNS + u32::from(code)).unwrap_or(charset::UNKNOWN)
}

/// How often the letters of a font stand between two small letters.
pub(crate) type Inside = [u32; 128];

/// Whether the letters of a font are as on the keys. Then ü, ä and ß are where others have Ä, a plus and a circumflex, and those do not
/// stand within words.
pub(crate) fn is_of_keys(inside: &Inside) -> bool {
    /// So many tell it.
    const ENOUGH: u32 = 3;
    let count = |codes: [u8; 3]| codes.iter().map(|&code| inside[usize::from(code)]).sum::<u32>();
    let keys = count(*b"}+^");
    keys >= ENOUGH && keys > count(*b"[]\x7f")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tables_are_whole() {
        for table in [USUAL, OF_KEYS, RUSSIAN, PHONETIC, MATHS] {
            assert_eq!(table.chars().count(), 96, "{table}");
        }
        for table in LOW.iter().map(|(_, table)| table).chain([&LOW_USUAL]).filter(|table| !table.is_empty())
        {
            assert_eq!(table.chars().count(), 31, "{table}");
        }
    }

    #[test]
    fn letters_by_font() {
        let of = |name: &[u8], codes: &[u8], keys: bool| -> String {
            let font = Font::new(name, keys);
            codes.iter().map(|&code| font.letter(code).unwrap_or_else(|| sign(code))).collect()
        };
        assert_eq!(of(b"GROTFE", b"@[]\\{}\x7f_\x01\x02\x13", false), "üöäÜÖÄß–{}\u{f013}");
        assert_eq!(of(b"GROTFE", b"}@+<\\*^z?", true), "üöäÜÖÄßy–");
        assert_eq!(of(b"R_GROT_4", b"Ghbdtn", false), "Привет");
        assert_eq!(of(b"RUSS_1_D", b"@[]", false), "хжэ");
        assert_eq!(of(b"PHONETIK", b"'INglIS", false), "ˈɪŋɡlɪʃ".replace('ɡ', "g"));
        assert_eq!(of(b"MATHEM", b"aeZ!", false), "∀∃ℤ|");
        assert_eq!(of(b"GRAPH1", b"a \x01", false), "\u{f061}\u{f020}\u{f001}");
        assert_eq!(of(b"ROKWEL11", b"\x07\x04", false), "éç");
        assert_eq!(Font::new(b"B\x8eNDER", false).name, "BÄNDER");
    }
}
