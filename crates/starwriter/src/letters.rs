//! Character sets by the numbers that StarWriter gives them, and the names that a file has in a list.

use docmeleon_packing::{charset, windows_font};

use crate::bytes::{Bytes, Record};

/// The set of fonts with signs.
const SIGNS: u8 = 10;

/// The set with a number, as Windows numbers them; none if it is one that this library does not have, or signs. What each number is
/// was seen by giving LibreOffice a file with all letters and another number each time.
pub(crate) fn page(number: u8) -> Option<u16> {
    Some(match number {
        0 | 1 | 9 | 11 | 12 | 22 => charset::WINDOWS_WEST,
        2 => charset::MAC_ROMAN,
        3 => 437,
        4 => 850,
        5 => 860,
        6 => 861,
        7 => 863,
        8 => 865,
        13 | 33 => 1250,
        16 | 34 => 1251,
        18 | 35 => 1253,
        19 | 37 => 1255,
        20 | 36 => 1254,
        23 => 737,
        24 => 775,
        25 => 852,
        26 => 855,
        27 => 857,
        28 => 862,
        29 => 864,
        30 => 866,
        31 => 869,
        32 => 874,
        38 => 1256,
        39 | 78 => 1257,
        40 => 1258,
        44 => 10_007,
        _ => return None,
    })
    .filter(|&page| charset::is_known(page))
}

/// Whether a font has signs instead of letters. Files do not always say it with the number of its set.
pub(crate) fn has_signs(font: &str, set: u8) -> bool {
    const OWN: &str = "StarBats";
    set == SIGNS || font.eq_ignore_ascii_case(OWN) || windows_font::has_signs(font)
}

/// The letters of a set as text.
pub(crate) fn text(set: u8, bytes: &[u8]) -> String {
    charset::decode(page(set).unwrap_or(charset::WINDOWS_WEST), bytes).into_owned()
}

/// Letters of a font with signs.
pub(crate) fn signs(bytes: &[u8]) -> String {
    let sign = |&byte: &u8| char::from_u32(0xf000 + u32::from(byte)).filter(|_| byte > 0x20).unwrap_or(' ');
    bytes.iter().map(sign).collect()
}

/// The names of a stream, which its records mean by their place.
#[derive(Clone, Debug, Default)]
pub(crate) struct Names(Vec<String>);

impl Names {
    /// The place that stands for no name.
    const NONE: u16 = 0xffff;

    pub(crate) fn of(record: &Record<'_>) -> Names {
        let mut bytes = Bytes(record.body);
        let (set, count) = (bytes.byte().unwrap_or(0), bytes.word().unwrap_or(0));
        let mut names = Vec::new();
        for _ in 0..count {
            // Before it stands which of the program's own names it is.
            let Some(name) = bytes.word().and_then(|_| bytes.words()) else { break };
            names.push(text(set, name));
        }
        Names(names)
    }

    pub(crate) fn get(&self, at: u16) -> Option<&str> {
        self.0.get(usize::from(at)).filter(|_| at != Names::NONE).map(|name| &name[..])
    }
}
