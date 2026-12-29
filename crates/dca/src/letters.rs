//! Letters. IBM's word processors had them in EBCDIC, with more than one table for what the codes from 40 to FF are.

/// The table that a file has if it says nothing else: "International number 1".
pub(crate) const USUAL: u16 = 256;
const INTERNATIONAL_5: u16 = 500;
const AMERICAN: u16 = 37;
/// Greek, mathematics and the lines of boxes.
const SYMBOLS: u16 = 259;

/// Table 500, sixteen codes in each row.
#[rustfmt::skip]
const LETTERS: [&str; 12] = [
    " \u{a0}âäàáãåçñ[.<(+!",
    "&éêëèíîïìß]$*);^",
    "-/ÂÄÀÁÃÅÇÑ¦,%_>?",
    "øÉÊËÈÍÎÏÌ`:#@'=\"",
    "Øabcdefghi«»ðýþ±",
    "°jklmnopqrªºæ¸Æ¤",
    "µ~stuvwxyz¡¿ÐÝÞ®",
    "¢£¥·©§¶¼½¾¬|¯¨´×",
    "{ABCDEFGHI\u{ad}ôöòóõ",
    "}JKLMNOPQR¹ûüùúÿ",
    "\\÷STUVWXYZ²ÔÖÒÓÕ",
    "0123456789³ÛÜÙÚ\0",
];

/// Table 259, sixteen codes in each row.
#[rustfmt::skip]
const SIGNS: [&str; 12] = [
    " \u{a0}⁼⁻⁺∞π∆→/[†<(©√",
    "≤¯⟨⟩℞∉∴↗↘‡]⋅≠)¨^",
    "-≥∨∧∥∠⟨⟩∓◊′♀♂_>∫",
    "∩∪⊂⊃⊕∟\0⊗˘`÷±°´″®",
    "‾αβψφεπληι┌├└│⎛⎝",
    "‰ϑκωμνοργθ┬┼┴™⎞⎠",
    "≅~στξ×δχυζ┐┤┘─⎰⎱",
    "₀₁₂₃₄₅₆₇₈₉⊥∑●£¤¥",
    "{∇∞ΨΦ←ΠΛ¶↑\u{ad}♦ˇ\0│␢",
    "}‗§Ω∂∿↓ℓΓΘ□■⍁‾⎲⎳",
    "\\\u{2007}Σ→Ξ∝Δ≡Υ≈∼¬►▲⌠⌡",
    "⁰¹²³⁴⁵⁶⁷⁸⁹0⅛⅜⅝⅞\0",
];

/// Whether a table is known here.
pub(crate) fn is_known(page: u16) -> bool {
    matches!(page, USUAL | INTERNATIONAL_5 | AMERICAN | SYMBOLS)
}

/// The letter of a byte from 40 on, if the table has one there. A table that is not known is read as the usual one.
pub(crate) fn letter(page: u16, byte: u8) -> Option<char> {
    let own = match (page, byte) {
        (AMERICAN, 0x4a) => '¢',
        (AMERICAN, 0x4f) => '|',
        (AMERICAN, 0x5a) => '!',
        (AMERICAN, 0x5f) => '¬',
        (AMERICAN, 0xb0) => '^',
        (AMERICAN, 0xba) => '[',
        (AMERICAN, 0xbb) => ']',
        (AMERICAN | INTERNATIONAL_5 | SYMBOLS, _) => '\0',
        (_, 0xb3) => '₧',
        (_, 0xb4) => 'ƒ',
        (_, 0xbf) => '‗',
        (_, 0xda) => 'ı',
        // As wide as a figure.
        (_, 0xe1) => '\u{2007}',
        _ => '\0',
    };
    let found = if own == '\0' {
        let place = usize::from(byte.checked_sub(0x40)?);
        let table = if page == SYMBOLS { &SIGNS } else { &LETTERS };
        table[place / 16].chars().nth(place % 16)?
    } else {
        own
    };
    (found != '\0').then_some(found)
}

/// Names of fields and of documents.
pub(crate) fn name(page: u16, bytes: &[u8]) -> String {
    let all: String = bytes.iter().filter_map(|&byte| letter(page, byte)).collect();
    all.trim().to_owned()
}

/// How wide each letter of the usual table is in the fonts with letters of more than one width, in sixtieths of an inch:
/// sixteen codes in each row.
const WIDTHS: [&[u8; 16]; 12] = [
    b"5555555556555555",
    b"6555533336555555",
    b"5577777777555555",
    b"5666644445555355",
    b"7565654663776665",
    b"5363765665557575",
    b"6554667665557775",
    b"5557555555555555",
    b"5777766774555555",
    b"5576777677366666",
    b"5567777776577777",
    b"5555555555577775",
];

/// How wide a letter is in such a font, in 1440ths of an inch.
pub(crate) fn width(byte: u8) -> i64 {
    let place = usize::from(byte.max(0x40) - 0x40);
    i64::from(WIDTHS[place / 16][place % 16] - b'0') * 24
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tables() {
        let of = |page: u16| -> String {
            [0x4f, 0x5a, 0x81, 0xc1, 0xf0, 0xb3]
                .map(|byte| letter(page, byte).unwrap_or('?'))
                .iter()
                .collect()
        };
        assert_eq!(of(256), "!]aA0₧");
        assert_eq!(of(500), "!]aA0·");
        assert_eq!(of(37), "|!aA0·");
        assert_eq!(of(259), "√]α∇⁰₃");
        assert_eq!(of(273), of(256));
        assert_eq!((letter(256, 0xff), letter(259, 0x76), letter(256, 0x20)), (None, None, None));
        for row in LETTERS.iter().chain(&SIGNS) {
            assert_eq!(row.chars().count(), 16);
        }
        assert_eq!(
            (letter(256, 0xca), letter(259, 0x8a), letter(256, 0xe9)),
            (Some('\u{ad}'), Some('┌'), Some('Z'))
        );
        assert_eq!(name(256, b"\xc1\x40\xc2\x40\x40"), "A B");
        assert_eq!((width(0x40), width(0x94), width(0x89), width(0x20)), (120, 168, 72, 120));
    }
}
