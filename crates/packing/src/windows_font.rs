//! What the names of Windows' fonts say: which hold signs instead of letters, and which are for the letters of other countries than
//! those of the West.

use crate::charset;

/// Fonts with signs that Windows, Office and SmartSuite have.
const SIGN_FONTS: [&str; 11] = [
    "Symbol",
    "Wingdings",
    "Wingdings 2",
    "Wingdings 3",
    "Webdings",
    "Zapf Dingbats",
    "ZapfDingbats",
    "Monotype Sorts",
    "MT Extra",
    "Marlett",
    "LotusWP Type",
];

/// What stands behind a font's name if its letters are not those of the West, with the number of its character set. Windows made up
/// these names for its own fonts, for programs that know no character sets.
const COUNTRIES: [(&str, u16); 5] =
    [("CE", 1250), ("CYR", 1251), ("Greek", 1253), ("TUR", 1254), ("Baltic", 1257)];

/// Fonts of the Far East that Windows had there, with their character set and what the names of others like them have in them too.
const FAR_EAST: [(&str, u16, &[&str]); 4] = [
    ("ＭＳ 明朝", 932, &["明朝", "ゴシック"]),
    ("宋体", 936, &["宋体", "仿宋", "黑体", "楷体"]),
    ("細明體", 950, &["明體", "楷體", "黑體"]),
    ("바탕체", 949, &["바탕", "굴림", "돋움", "궁서", "명조", "고딕"]),
];

/// Whether the letters of a font are signs.
pub fn has_signs(name: &str) -> bool {
    SIGN_FONTS.iter().any(|known| known.eq_ignore_ascii_case(name))
}

/// The character set that a font's name tells of, if it does: "Arial CE" and "Arial CE Bold" have the letters of Central Europe.
pub fn character_set(name: &str) -> Option<u16> {
    // Its first word is what it is called.
    let mut words = name.split([' ', '/']).skip(1);
    // Others than Windows' own have the whole word.
    let of = |word| country(word).map(|(_, set)| set).or((word == "Cyrillic").then_some(1251));
    let country = words.find_map(of);
    let has = |parts: &[&str]| parts.iter().any(|part| name.contains(part));
    country.or_else(|| FAR_EAST.iter().find(|(_, _, parts)| has(parts)).map(|(_, set, _)| *set))
}

fn country(word: &str) -> Option<(&'static str, u16)> {
    COUNTRIES.into_iter().find(|(country, _)| country.eq_ignore_ascii_case(word))
}

/// The name of a font as programs of the time have it, in the character set of its own country, and that set if the name tells.
pub fn name(bytes: &[u8]) -> (String, Option<u16>) {
    if !bytes.is_ascii() {
        for (_, set, _) in FAR_EAST {
            let name = charset::decode(set, bytes);
            if character_set(&name) == Some(set) {
                return (name.into_owned(), Some(set));
            }
        }
    }
    let name = charset::decode(charset::WINDOWS_WEST, bytes).into_owned();
    let set = character_set(&name);
    (name, set)
}

/// The fonts that Windows has for the letters of other countries instead of this one, each with its character set.
pub fn elsewhere(name: &str) -> impl Iterator<Item = (String, u16)> {
    let words = name.split(' ').enumerate().filter(|(at, word)| *at == 0 || country(word).is_none());
    let base = words.map(|(_, word)| word).collect::<Vec<_>>().join(" ");
    let countries = COUNTRIES.into_iter().map(move |(country, set)| (format!("{base} {country}"), set));
    countries.chain(FAR_EAST.into_iter().map(|(name, set, _)| (name.to_owned(), set)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_tell_what_is_in_a_font() {
        assert!(has_signs("wingdings") && !has_signs("Arial"));
        assert_eq!(character_set("NTTimes/Cyrillic"), Some(1251));
        let sets =
            ["Arial", "Arial CE", "Times New Roman Cyr", "Arial Cyr Italic", "Greek", "Courier New TUR"];
        let known = [None, Some(1250), Some(1251), Some(1251), None, Some(1254)];
        assert_eq!(sets.map(character_set), known);
        assert!(elsewhere("Arial").all(|(name, set)| character_set(&name) == Some(set)));
        assert_eq!(elsewhere("Times New Roman Cyr").next().unwrap().0, "Times New Roman CE");
    }

    #[test]
    fn names_of_the_far_east() {
        assert_eq!(name(b"\x96\xbe\x92\xa9"), ("明朝".into(), Some(932)));
        assert_eq!(name(b"\xcb\xce\xcc\xe5"), ("宋体".into(), Some(936)));
        assert_eq!(name(b"\xb2\xd3\xa9\xfa\xc5\xe9"), ("細明體".into(), Some(950)));
        assert_eq!(name(b"\xb9\xd9\xc5\xc1\xc3\xbc"), ("바탕체".into(), Some(949)));
        assert_eq!(name(b"Gr\xf8nland"), ("Grønland".into(), None));
    }
}
