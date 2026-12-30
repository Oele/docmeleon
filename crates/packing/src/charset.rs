//! Character sets of the time before Unicode, by the numbers that Windows gives them.

use std::borrow::Cow;

use encoding_rs::Encoding;
use oem_cp::code_table::{DECODING_TABLE_CP_MAP, ENCODING_TABLE_CP_MAP};

use crate::mac_sets::upper_half;

/// The set of the classic Mac OS in the West.
pub const MAC_ROMAN: u16 = 10_000;
/// The set of Windows in the West.
pub const WINDOWS_WEST: u16 = 1252;

/// ISO 8859-2, the set of Unix and the web in Central Europe.
pub const ISO_LATIN_2: u16 = 28_592;

/// What stands for a character that is not known.
pub const UNKNOWN: char = char::REPLACEMENT_CHARACTER;

fn encoding(page: u16) -> Option<&'static Encoding> {
    Some(match page {
        874 => encoding_rs::WINDOWS_874,
        932 => encoding_rs::SHIFT_JIS,
        936 => encoding_rs::GBK,
        949 | 1361 => encoding_rs::EUC_KR,
        950 => encoding_rs::BIG5,
        1250 => encoding_rs::WINDOWS_1250,
        1251 => encoding_rs::WINDOWS_1251,
        1252 | 819 => encoding_rs::WINDOWS_1252,
        1253 => encoding_rs::WINDOWS_1253,
        1254 => encoding_rs::WINDOWS_1254,
        1255 => encoding_rs::WINDOWS_1255,
        1256 => encoding_rs::WINDOWS_1256,
        1257 => encoding_rs::WINDOWS_1257,
        1258 => encoding_rs::WINDOWS_1258,
        MAC_ROMAN => encoding_rs::MACINTOSH,
        10_007 => encoding_rs::X_MAC_CYRILLIC,
        ISO_LATIN_2 => encoding_rs::ISO_8859_2,
        65_001 => encoding_rs::UTF_8,
        _ => return None,
    })
}

/// Whether [`decode`] knows a set.
pub fn is_known(page: u16) -> bool {
    page != 1361
        && (encoding(page).is_some()
            || upper_half(page).is_some()
            || DECODING_TABLE_CP_MAP.contains_key(&page))
}

/// Whether a set is one of DOS with one byte for each character.
pub fn is_dos(page: u16) -> bool {
    encoding(page).is_none() && DECODING_TABLE_CP_MAP.contains_key(&page)
}

/// The byte of a character in one of the sets of DOS, if it has it.
pub fn encode_dos(page: u16, c: char) -> Option<u8> {
    if c.is_ascii() {
        return (!c.is_ascii_control()).then_some(c as u8);
    }
    ENCODING_TABLE_CP_MAP.get(&page)?.get(&c).copied()
}

/// The text of these bytes in the set with this number, with [`UNKNOWN`] for each character that the set does not have.
/// A set that is not known is read as that of Windows in the West.
pub fn decode(page: u16, bytes: &[u8]) -> Cow<'_, str> {
    if let Some(upper) = upper_half(page) {
        let of = |&byte: &u8| byte.checked_sub(0x80).map_or(char::from(byte), |at| upper[usize::from(at)]);
        return Cow::Owned(bytes.iter().map(of).collect());
    }
    if let (None, Some(table)) = (encoding(page), DECODING_TABLE_CP_MAP.get(&page)) {
        return Cow::Owned(table.decode_string_lossy(bytes));
    }
    encoding(page).unwrap_or(encoding_rs::WINDOWS_1252).decode_without_bom_handling(bytes).0
}

/// A character that Apple put in one of the sets of Asia, where Windows has nothing or the first byte of a pair.
fn of_apple(page: u16, byte: u8) -> Option<char> {
    Some(match (page, byte) {
        (932 | 950, 0x80) => '\\',
        (936, 0x80) => 'ü',
        (949, 0x81) => '₩',
        (949, 0x82) => '–',
        (949, 0x84) => '\u{ff3f}',
        (949, 0x80) | (932 | 936 | 950, 0xa0) => '\u{a0}',
        (949, 0x83) | (932 | 936 | 950, 0xfd) => '©',
        (932 | 936 | 950, 0xfe) => '™',
        (932 | 936 | 949 | 950, 0xff) => '…',
        _ => return None,
    })
}

/// The text of these bytes as a Macintosh for that script has it: [`decode`], with what Apple put in the sets of Asia.
pub fn mac_text(page: u16, bytes: &[u8]) -> Cow<'_, str> {
    let mut text = Cow::Borrowed("");
    let (mut start, mut at) = (0, 0);
    while let Some(&byte) = bytes.get(at) {
        if let Some(c) = of_apple(page, byte) {
            text += decode(page, &bytes[start..at]);
            text.to_mut().push(c);
            start = at + 1;
        }
        let is_one = byte < 0x80 || start > at || page == 932 && matches!(byte, 0xa1..=0xdf);
        at += if is_one || encoding(page).is_none_or(encoding_rs::Encoding::is_single_byte) { 1 } else { 2 };
    }
    text + decode(page, &bytes[start..])
}

/// The byte of a character in the set of Windows in the West, if it has it.
pub fn windows_west(c: char) -> Option<u8> {
    match c {
        ' '..='~' | '\u{a0}'..='\u{ff}' => Some(c as u8),
        _ => {
            let (bytes, len) = encode(WINDOWS_WEST, c)?;
            (len == 1).then_some(bytes[0])
        }
    }
}

/// The bytes of a character in one of Windows' sets, and how many there are, if the set has it.
pub fn encode(page: u16, c: char) -> Option<([u8; 2], usize)> {
    let mut text = [0; 4];
    let (bytes, _, lost) = encoding(page)?.encode(c.encode_utf8(&mut text));
    // Codes that a set leaves empty stand for control characters.
    match bytes[..] {
        _ if lost || c.is_control() => None,
        [one] => Some(([one, 0], 1)),
        [one, two] => Some(([one, two], 2)),
        _ => None,
    }
}

/// The character of a byte in Mac OS Roman as it was until 1998, when the euro took the place of the sign for any money.
pub fn old_mac_roman(byte: u8) -> char {
    match byte {
        0xdb => '¤',
        _ => decode(MAC_ROMAN, &[byte]).chars().next().unwrap_or(UNKNOWN),
    }
}

/// The characters of the Atari ST from 0x80 on, as Unicode's table has them.
const ATARI_ST: [char; 128] = [
    'Ç', 'ü', 'é', 'â', 'ä', 'à', 'å', 'ç', 'ê', 'ë', 'è', 'ï', 'î', 'ì', 'Ä', 'Å', 'É', 'æ', 'Æ', 'ô', 'ö',
    'ò', 'û', 'ù', 'ÿ', 'Ö', 'Ü', '¢', '£', '¥', 'ß', 'ƒ', 'á', 'í', 'ó', 'ú', 'ñ', 'Ñ', 'ª', 'º', '¿', '⌐',
    '¬', '½', '¼', '¡', '«', '»', 'ã', 'õ', 'Ø', 'ø', 'œ', 'Œ', 'À', 'Ã', 'Õ', '¨', '´', '†', '¶', '©', '®',
    '™', 'ĳ', 'Ĳ', '\u{5d0}', '\u{5d1}', '\u{5d2}', '\u{5d3}', '\u{5d4}', '\u{5d5}', '\u{5d6}', '\u{5d7}',
    '\u{5d8}', '\u{5d9}', '\u{5db}', '\u{5dc}', '\u{5de}', '\u{5e0}', '\u{5e1}', '\u{5e2}', '\u{5e4}',
    '\u{5e6}', '\u{5e7}', '\u{5e8}', '\u{5e9}', '\u{5ea}', '\u{5df}', '\u{5da}', '\u{5dd}', '\u{5e3}',
    '\u{5e5}', '§', '∧', '∞', 'α', 'β', 'Γ', 'π', 'Σ', 'σ', 'µ', 'τ', 'Φ', 'Θ', 'Ω', 'δ', '∮', 'φ', '∈', '∩',
    '≡', '±', '≥', '≤', '⌠', '⌡', '÷', '≈', '°', '∙', '·', '√', 'ⁿ', '²', '³', '¯',
];

/// The character of a byte on the Atari ST.
pub fn atari_st(byte: u8) -> char {
    byte.checked_sub(0x80).map_or(char::from(byte), |at| ATARI_ST[usize::from(at)])
}

/// The letters of Czech and Slovak as the brothers Kamenický put them in the set of the first PCs, from 0x80 on; the rest is as it was.
const KAMENICKY: [char; 46] = [
    'Č', 'ü', 'é', 'ď', 'ä', 'Ď', 'Ť', 'č', 'ě', 'Ě', 'Ĺ', 'Í', 'ľ', 'ĺ', 'Ä', 'Á', 'É', 'ž', 'Ž', 'ô', 'ö',
    'Ó', 'ů', 'Ú', 'ý', 'Ö', 'Ü', 'Š', 'Ľ', 'Ý', 'Ř', 'ť', 'á', 'í', 'ó', 'ú', 'ň', 'Ň', 'Ů', 'Ô', 'š', 'ř',
    'ŕ', 'Ŕ', '¼', '§',
];

/// The character of a byte in the set of the brothers Kamenický.
pub fn kamenicky(byte: u8) -> char {
    let own = byte.checked_sub(0x80).and_then(|at| KAMENICKY.get(usize::from(at)).copied());
    own.unwrap_or_else(|| decode(437, &[byte]).chars().next().unwrap_or(UNKNOWN))
}

/// A name or another short text in Mac OS Roman.
pub fn mac_roman_text(bytes: &[u8]) -> String {
    bytes.iter().map(|&byte| old_mac_roman(byte)).collect()
}

/// The byte of a character in Mac OS Roman, if it has it: the euro and the sign that was there before it have the same.
pub fn mac_roman(c: char) -> Option<u8> {
    if c == '¤' {
        return Some(0xdb);
    }
    if c.is_ascii() {
        return (!c.is_ascii_control()).then_some(c as u8);
    }
    let mut text = [0; 4];
    let (bytes, _, lost) = encoding_rs::MACINTOSH.encode(c.encode_utf8(&mut text));
    (!lost && bytes.len() == 1 && !c.is_control()).then(|| bytes[0])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sets_of_every_kind() {
        assert_eq!(decode(1252, b"\x93caf\xe9\x94 \x80"), "“café” €");
        assert_eq!(decode(MAC_ROMAN, b"\xd2caf\x8e\xd3 \xa5"), "“café” •");
        assert_eq!(decode(437, b"caf\x82 \xe3"), "café π");
        assert_eq!(decode(850, b"\xd5"), "ı");
        assert_eq!(decode(1251, b"\xcf\xf0"), "Пр");
        assert_eq!(decode(932, b"\x93\xfa\x96\x7b"), "日本");
        assert_eq!(mac_text(932, b"\xfd\xa0\xb1\x93\xfa\x96\x80Mac\xfe\xff\x80"), "©\u{a0}ｱ日摩Mac™…\\");
        assert_eq!(mac_text(949, b"\xb0\xa1\x80\x81\x82\x83\x84\xff"), "가\u{a0}₩–©\u{ff3f}…");
        assert_eq!(mac_text(950, b"\xa4\xa4\xa4\xfd\xfe\xfd"), "中王™©");
        assert_eq!(mac_text(936, b"\xd6\xd0\x80\xd6"), "中ü\u{fffd}");
        assert_eq!(mac_text(MAC_ROMAN, b"a\xfe\xff"), decode(MAC_ROMAN, b"a\xfe\xff"));
        assert_eq!(decode(10_005, b"\xf9\xec\xe5\xed\xa0a"), "\u{5e9}\u{5dc}\u{5d5}\u{5dd} a");
        assert_eq!(decode(10_004, b"\xc7\xe4\xb1"), "\u{627}\u{644}\u{661}");
        assert_eq!((decode(10_006, b"\xe1\xe2"), decode(10_029, b"\x8b\x97")), ("αβ".into(), "čó".into()));
        // One that nobody has: as Windows in the West.
        assert_eq!(decode(4, b"\xe9"), "é");
        assert_eq!([437, 850, 1252, 932, 10_000].map(is_known), [true; 5]);
        assert_eq!([4, 1361, 0].map(is_known), [false; 3]);
    }

    #[test]
    fn bytes_of_dos_come_back() {
        for page in [437, 850, 852, 866] {
            for b in 0x20..=0xffu8 {
                let c = decode(page, &[b]).chars().next().unwrap();
                assert!(c.is_control() || encode_dos(page, c) == Some(b), "{page} {b:x}");
            }
        }
        assert_eq!([encode_dos(437, 'Ж'), encode_dos(437, '\n'), encode_dos(1, 'é')], [None; 3]);
        assert_eq!([437, 1252, 1].map(is_dos), [true, false, false]);
    }

    #[test]
    fn bytes_of_windows_west_come_back() {
        for b in 0x20..=0xffu8 {
            let text = decode(1252, &[b]).into_owned();
            let c = text.chars().next().unwrap();
            assert_eq!(windows_west(c), (!c.is_control()).then_some(b), "{b:x}");
        }
        assert_eq!([windows_west('π'), windows_west('\n'), windows_west('日')], [None; 3]);
    }

    #[test]
    fn mac_roman_there_and_back() {
        for byte in (0x20..0x7f).chain(0x80..=0xff) {
            let text = decode(MAC_ROMAN, &[byte]).into_owned();
            assert_eq!(mac_roman(text.chars().next().unwrap()), Some(byte), "{text}");
        }
        assert_eq!([old_mac_roman(0xdb), old_mac_roman(0x8e), old_mac_roman(b'a')], ['¤', 'é', 'a']);
        assert_eq!(mac_roman('¤'), mac_roman('€'));
        assert_eq!([mac_roman('\u{f8ff}'), mac_roman('日'), mac_roman('\t')], [Some(0xf0), None, None]);
    }
}
