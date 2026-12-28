//! What the signs of fonts such as Symbol are in Unicode.
//!
//! Documents have such a sign as its code in the font, at U+F000 and up, and that says something only together with the font. Old
//! programs have a sign of their own for many of them.

/// The signs of Symbol, from 0x20 on, without the rows from 0x80 to 0x9f. There is nothing where a zero is, or a part of a sign.
const SYMBOL: [&str; 12] = [
    " !∀#∃%&∋()∗+,−./",
    "0123456789:;<=>?",
    "≅ΑΒΧΔΕΦΓΗΙϑΚΛΜΝΟ",
    "ΠΘΡΣΤΥςΩΞΨΖ[∴]⊥_",
    "\0αβχδεφγηιϕκλμνο",
    "πθρστυϖωξψζ{|}∼\0",
    "€ϒ′≤⁄∞ƒ♣♦♥♠↔←↑→↓",
    "°±″≥×∝∂•÷≠≡≈…\0\0↵",
    "ℵℑℜ℘⊗⊕∅∩∪⊃⊇⊄⊂⊆∈∉",
    "∠∇®©™∏√⋅¬∧∨⇔⇐⇑⇒⇓",
    "◊〈®©™∑\0\0\0\0\0\0\0\0\0\0",
    "\0〉∫⌠\0⌡\0\0\0\0\0\0\0\0\0\0",
];

/// Those of Wingdings that stand before the items of lists, or are marks and arrows. Where Unicode has several that are nearly the
/// same, this is the one that is oldest.
const WINGDINGS: [(u8, char); 29] = [
    (0x4a, '☺'),
    (0x4c, '☹'),
    (0x6c, '●'),
    (0x6e, '■'),
    (0x6f, '□'),
    (0x71, '❑'),
    (0x72, '❒'),
    (0x75, '◆'),
    (0x76, '❖'),
    (0x9e, '∙'),
    (0x9f, '•'),
    (0xa1, '○'),
    (0xa7, '▪'),
    (0xa8, '□'),
    (0xd8, '➢'),
    (0xdf, '←'),
    (0xe0, '→'),
    (0xe1, '↑'),
    (0xe2, '↓'),
    (0xe8, '➔'),
    (0xef, '⇦'),
    (0xf0, '⇨'),
    (0xf1, '⇧'),
    (0xf2, '⇩'),
    (0xfb, '✗'),
    (0xfc, '✓'),
    (0xfd, '☒'),
    (0xfe, '☑'),
    (0x20, ' '),
];

/// What a character from U+F020 to U+F0FF is in this font, if it is known. Without a font that has signs it is taken for one of
/// Symbol.
pub fn sign(font: &str, c: char) -> Option<char> {
    let code = u8::try_from(u32::from(c).checked_sub(0xf000)?).ok()?;
    if font.eq_ignore_ascii_case("Wingdings") {
        return WINGDINGS.iter().find(|known| known.0 == code).map(|known| known.1);
    }
    if !font.eq_ignore_ascii_case("Symbol") && crate::windows_font::has_signs(font) {
        return None;
    }
    let row = match code >> 4 {
        row @ 2..=7 => row - 2,
        row @ 10..=15 => row - 4,
        _ => return None,
    };
    SYMBOL[usize::from(row)].chars().nth(usize::from(code & 15)).filter(|&c| c != '\0')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn signs_of_fonts() {
        assert!(SYMBOL.iter().all(|row| row.chars().count() == 16));
        let all = [
            ("Symbol", '\u{f0b7}', Some('•')),
            ("symbol", '\u{f061}', Some('α')),
            ("Symbol", '\u{f060}', None),
            ("Symbol", '\u{f020}', Some(' ')),
            ("Symbol", '\u{f0f1}', Some('\u{232a}')),
            ("Symbol", '\u{f085}', None),
            ("Arial", '\u{f0b7}', Some('•')),
            ("Wingdings", '\u{f0b7}', None),
            ("Wingdings", '\u{f0a7}', Some('▪')),
            ("Webdings", '\u{f061}', None),
            ("Symbol", 'a', None),
            ("Symbol", '\u{f100}', None),
        ];
        for (font, c, sign_of) in all {
            assert_eq!(sign(font, c), sign_of, "{font} {c:?}");
        }
    }
}
