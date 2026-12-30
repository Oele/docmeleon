//! The fonts and which sign is at which key of them.
//!
//! All letters of ChiWriter are as wide as a column. A font is a name, and what is at its keys was seen in the fonts for the screen that
//! came with the program, and in the table by which the makers' own converter makes TeX of them.

use docmeleon_core::Length;
use docmeleon_packing::charset;
use docmeleon_text::{CharProps, Underline};

/// Nothing is at this key.
const NONE: char = charset::UNKNOWN;
/// The second half of a sign that is two columns wide.
const HALF: char = '\u{200b}';

/// The signs at the keys from `!` to `~`; a blank where there is none.
type Keys = &'static str;

const SYMBOL: Keys = concat!(
    " ¨ £  ”     —•´ ∗†‡         \u{200b}▶  ",
    "  ©            ¶ ®§™    ¥ ",
    " ` ˆ_“",
    "→¯¢˙ ƒ             \u{a0}˘ˇ˜   ",
    "   ~",
);
const GREEK: Keys = concat!(
    "                                ",
    "ΑΒΧΔΕΦΓΗΙΨΚΛΜΝΟΠΘΡΣΤΥ ΩΞ Ζ",
    "      ",
    "αβχδεϕγηιψκλμνοπθρστυφωξϑζ",
    "    ",
);
const MATH_1: Keys = concat!(
    "∤″≢≠∴ ′↪→×±≪∓≫ –⊥∠¬⇐⇔⇒∝∞⊢÷≃≤≅≥ ≇",
    "∀⊃⊂∇∃  ᴴ∫ ∮→ ∥∅■• ∑ᵀ  ·   ",
    "   ∧≡ ",
    "ℵ⊇⊆∂∈⫫ ℏ∫ ∮ ∉∩∅□∘∋⊕⊗∪∨⊙⊖  ",
    " | ≈",
);
const MATH_2: Keys = concat!(
    "┌‖⎡⎤ ⎛└╭╮⎞‾ _ /╯└┘⎣⎦┌┐⎝⎠╰   _ │┐",
    "𝔸𝔹ℂ𝔻𝔼𝔽𝔾ℍ𝕀𝕁𝕂𝕃𝕄ℕ𝕆ℙℚℝ𝕊𝕋𝕌𝕍𝕎𝕏𝕐ℤ",
    " \\  ‾ ",
    "⎲⎳⟩ ┤⊓⊔ ⌠⌡∮  ∩‖∏‖√<∠∪‖ ∨∧ ",
    "{│} ",
);
const LINES: Keys = concat!(
    "┆═▐   ╸▚▀▒═┴─┘╱▄│┃▌█▓▒░▒▞═╺↓━↘⋰║",
    "╠╧╝╣╗╞╪╡↑←╳→↙╛↗┊╔╒╬╤↖╘╦╩╕╚",
    "╶╲╴ ╌╻",
    "┣╨┛┫┓╟╫╢┬├┼┤└╜┐╷┏╓╋╥┌╙┳┻╖┗",
    "╶⋱╌╷",
);
const FOREIGN: Keys = concat!(
    "¡¨ØÆŒ ´Þ   ã–ÿ   åøæœ   þÐðÃ Ÿ¿Å",
    "Ä ÇÂÊÀÏÍÙÎÌŁÕÑÖÓËÈÁÜÛ˘ÉŞÚČ",
    "ôšòˆ `",
    "äßçâêàïíùîìłõñöóëèáüûˇéşúč",
    "ÔŠÒ˜",
);
/// Russian as the makers put it, by how the letters sound.
const RUSSIAN: Keys = concat!(
    "!\"ё$%&'()*Э,-./0123456789:;«э»?ъ",
    "АБЦДЕФГХИЖКЛМНОПЧРСТУВШЯЫЗ",
    "юйщЪ_ь",
    "абцдефгхижклмнопчрстувшяыз",
    "ЮЙЩЬ",
);
/// Russian as it is on the keys in Russia, in the fonts that people made there.
const RUSSIAN_KEYS: Keys = concat!(
    "!Э:;%.э()*+б-ю/0123456789ЖжБ=Ю?\"",
    "ФИСВУАПРШОЛДЬТЩЗЙКЫЕГМЦЧНЯ",
    "х §,_ъ",
    "фисвуапршолдьтщзйкыегмцчня",
    "Х №Ъ",
);
/// The pieces of formulas in chemistry, as lines that are like them.
const CHEMISTRY: Keys = concat!(
    "/╵╭╮//╷()\\≡╯┄│/┤╭╮╭╮///\\├>╶(═┆/\\",
    "/\\⅄Y╰Y/\\//\\<)/∩∪\\╯\\\\\\⅄/Y\\⅄",
    "│\\│/─‖",
    "∩\\∧∧∪∨///<>╶╰\\┴┴╰╯∪\\\\∨╯∪\\∩",
    "│\\│⦀",
);

/// The signs that stand above a letter, with what puts them there.
const ACCENTS: &[(char, char)] = &[
    ('`', '\u{300}'),
    ('´', '\u{301}'),
    ('ˆ', '\u{302}'),
    ('˜', '\u{303}'),
    ('¯', '\u{304}'),
    ('˘', '\u{306}'),
    ('˙', '\u{307}'),
    ('¨', '\u{308}'),
    ('ˇ', '\u{30c}'),
    ('→', '\u{20d7}'),
    ('∤', '\u{338}'),
];

/// Signs of the usual fonts that stand for others if they are above a letter.
const HIGH_ACCENTS: &[(char, char)] = &[
    ('^', '\u{302}'),
    ('~', '\u{303}'),
    ('-', '\u{305}'),
    ('_', '\u{305}'),
    ('─', '\u{305}'),
    ('—', '\u{305}'),
    ('.', '\u{307}'),
    ('"', '\u{308}'),
];

/// The letters beyond those of ASCII.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Set {
    /// A code page of DOS.
    Page(u16),
    /// The set of the brothers Kamenický, in the Czech versions.
    Kamenicky,
}

/// What a sign is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Glyph {
    Char(char),
    /// It belongs to the sign before it.
    Nothing,
    /// Not known.
    Unknown,
}

/// What is known of a font.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Face {
    pub(crate) props: CharProps,
    /// None if it has the usual letters.
    keys: Option<Keys>,
    /// Whether what its letters look like is known.
    pub(crate) is_known: bool,
}

impl Face {
    /// The font with this name.
    pub(crate) fn of(name: &[u8]) -> Face {
        let name = String::from_utf8_lossy(name).to_ascii_uppercase();
        let has = |part: &str| name.contains(part);
        // `NORM__R` and `RITALIC`: people in Russia called theirs so.
        let is_russian = name.starts_with("RUS")
            || name.ends_with("_R")
            || name.ends_with("_RR")
            || ["RITALIC", "RUNDERLN", "RSMALL", "RBOLD", "NORM_SR", "SMALL_R"].contains(&&*name);
        let keys = match &*name {
            "SYMBOL" => Some(SYMBOL),
            "GREEK" => Some(GREEK),
            "MATHI" | "MATH" | "MATH_I" => Some(MATH_1),
            "MATHII" | "DRAWSYM" => Some(MATH_2),
            "LINEDRAW" => Some(LINES),
            "FOREIGN" => Some(FOREIGN),
            "RUSSIAN" | "RUSSITAL" | "RUSSBOLD" | "RUSSSMAL" => Some(RUSSIAN),
            "CHEM1" => Some(CHEMISTRY),
            _ if is_russian => Some(RUSSIAN_KEYS),
            _ => None,
        };
        let is_script = matches!(&*name, "SCRIPT" | "GOTHIC");
        let looks = [
            has("BOLD"),
            has("ITAL") || name.contains("_S") && is_russian,
            has("UNDER") || has("RUNDER"),
            has("SMALL") || has("SMAL"),
            name == "SHADOW",
        ];
        let is_usual = ["STANDARD", "COMPUTER", "ORATOR", "NORM", "NULL", ""].iter().any(|usual| {
            *usual == &*name
                || !usual.is_empty() && name.strip_prefix(usual).is_some_and(|rest| rest.starts_with('_'))
        });
        let on = |at: usize| looks[at].then_some(true);
        Face {
            props: CharProps {
                font: is_script
                    .then(|| if name == "SCRIPT" { "Script" } else { "Old English Text MT" }.into()),
                bold: on(0),
                italic: on(1),
                underline: on(2).map(|_| Underline::Single),
                size: on(3).map(|_| Length::points(9)),
                shadow: on(4),
                ..CharProps::default()
            },
            keys,
            is_known: keys.is_some() || is_usual || looks.contains(&true),
        }
    }

    /// What is at a key.
    pub(crate) fn glyph(&self, key: u8, set: Set) -> Glyph {
        let Some(keys) = self.keys else { return Glyph::Char(letter(key, set)) };
        let sign = match key {
            b' ' => ' ',
            b'!'..=b'~' => {
                // Most of these are more than one byte long, and few of them are asked for in one file.
                let sign = keys.chars().nth(usize::from(key - b'!')).unwrap_or(NONE);
                if sign == ' ' { NONE } else { sign }
            }
            _ => letter(key, set),
        };
        match sign {
            HALF => Glyph::Nothing,
            NONE => Glyph::Unknown,
            sign => Glyph::Char(sign),
        }
    }
}

fn letter(key: u8, set: Set) -> char {
    match (key, set) {
        (b' '..=b'~', _) => char::from(key),
        (0..0x20, _) => NONE,
        (0x7f, _) => '§',
        (_, Set::Page(page)) => charset::decode(page, &[key]).chars().next().unwrap_or(NONE),
        (_, Set::Kamenicky) => charset::kamenicky(key),
    }
}

/// The key of an upright line of which this key is the lower half.
pub(crate) fn upright(key: u8, lower: char) -> Option<u8> {
    let whole = match (key, lower) {
        (b'p', '╷') => b'1',
        (b'~', '╷') => b'@',
        (b'`', '╻') => b'2',
        _ => return None,
    };
    Some(whole)
}

/// Whether it is on the letter before it.
pub(crate) fn is_combining(c: char) -> bool {
    matches!(c, '\u{300}'..='\u{36f}' | '\u{20d0}'..='\u{20ff}')
}

/// Whether a line goes up or down from here.
pub(crate) fn is_upright(sign: char) -> bool {
    ('\u{2502}'..='\u{257b}').contains(&sign)
        && !matches!(sign, '┄' | '┅' | '┈' | '┉' | '╌' | '╍' | '═' | '╴' | '╶' | '╸' | '╺')
}

/// The sign that two halves make.
pub(crate) fn joined(above: char, below: char) -> Option<char> {
    let whole = match (above, below) {
        ('⌠', '⌡') => '∫',
        ('⎲', '⎳') | ('<', '∠') => '∑',
        ('∏', '‖') => '∏',
        ('⊓', '⊔') => '∐',
        ('∩', '‖') => '⋂',
        ('‖', '∪') => '⋃',
        ('⎛' | '╭', '⎝' | '╰') => '(',
        ('⎞' | '╮', '⎠' | '╯') => ')',
        ('⎡' | '┌', '⎣' | '└') => '[',
        ('⎤' | '┐', '⎦' | '┘') => ']',
        _ => return None,
    };
    Some(whole)
}

/// What puts a sign above the letter before it, or through it, if it is one that is meant for that. Some are that only if they are
/// above it.
pub(crate) fn accent(sign: char, level: i16) -> Option<char> {
    let list = if level > 0 { [ACCENTS, HIGH_ACCENTS] } else { [ACCENTS, &[]] };
    list.into_iter().flatten().find(|(own, _)| *own == sign).map(|(_, accent)| *accent)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_key_has_its_place() {
        for keys in [SYMBOL, GREEK, MATH_1, MATH_2, LINES, FOREIGN, RUSSIAN, RUSSIAN_KEYS, CHEMISTRY] {
            assert_eq!(keys.chars().count(), 94, "{keys}");
        }
        let sign = |font: &str, key| Face::of(font.as_bytes()).glyph(key, Set::Page(437));
        for (font, key, c) in [
            ("SYMBOL", b'P', '¶'),
            ("SYMBOL", b'`', '“'),
            ("SYMBOL", b'c', '¢'),
            ("SYMBOL", b'~', '~'),
            ("GREEK", b'a', 'α'),
            ("GREEK", b'W', 'Ω'),
            ("MATHI", b'_', '≡'),
            ("MATHI", b'e', '∈'),
            ("MATHI", b'~', '≈'),
            ("MATHII", b'R', 'ℝ'),
            ("MATHII", b'_', '‾'),
            ("MATHII", b'{', '{'),
            ("LINEDRAW", b'A', '╠'),
            ("LINEDRAW", b'j', '├'),
            ("LINEDRAW", b'z', '┗'),
            ("FOREIGN", b'[', 'ô'),
            ("FOREIGN", b'z', 'č'),
            ("RUSSIAN", b'z', 'з'),
            ("RUSSIAN", b'[', 'ю'),
            ("NORM__R", b'z', 'я'),
            ("RUSS", b'^', ','),
            ("CHEM1", b'l', '╶'),
            ("CHEM1", b'~', '⦀'),
            ("ITALIC", b'x', 'x'),
            ("BOLD", 0x81, 'ü'),
        ] {
            assert_eq!(sign(font, key), Glyph::Char(c), "{font} {}", char::from(key));
        }
        assert_eq!(sign("SYMBOL", b'='), Glyph::Nothing);
        assert_eq!(sign("SYMBOL", b'A'), Glyph::Unknown);
    }
}
