//! The letters of old files, which have a byte each in the character set of their font.

use docmeleon_packing::charset;
use docmeleon_packing::mac_font::CHICAGO_SIGNS;

/// In text of Word for the Macintosh a sign that stands for something else, such as the page number, is this and its own number.
pub(super) const SIGN_OF_MAC: u16 = 0xee00;

/// The character set that Windows numbers so for a font; none if the font has that of the file. This is so with the number for the
/// Macintosh (77) too: a file of Windows can have it, and its letters are those of Windows all the same.
pub(super) fn page_of_charset(charset: u8) -> Option<u16> {
    Some(match charset {
        2 => 1252,
        128 => 932,
        129 => 949,
        134 => 936,
        136 => 950,
        161 => 1253,
        162 => 1254,
        163 => 1258,
        177 => 1255,
        178 => 1256,
        186 => 1257,
        204 => 1251,
        222 => 874,
        238 => 1250,
        _ => return None,
    })
}

/// The character set of Windows where this language is spoken.
pub(super) fn page_of_language(language: u16) -> u16 {
    match language & 0x3ff {
        0x01 | 0x20 | 0x29 => 1256,
        0x02 | 0x19 | 0x22 | 0x23 | 0x2f => 1251,
        0x05 | 0x0e | 0x15 | 0x18 | 0x1b | 0x1c | 0x24 => 1250,
        // Serbian has two scripts, and Croatian this one.
        0x1a if matches!(language, 0x0c1a | 0x1c1a) => 1251,
        0x1a => 1250,
        0x08 => 1253,
        0x0d => 1255,
        0x1f => 1254,
        0x1e => 874,
        0x25..=0x27 => 1257,
        0x2a => 1258,
        _ => 1252,
    }
}

pub(super) fn is_from_right_to_left(language: u16) -> bool {
    matches!(language & 0x3ff, 0x01 | 0x0d | 0x20 | 0x29)
}

/// What says how letters are to be read.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct LetterLook {
    pub(super) font: u16,
    /// Whether the text says to be of the Macintosh, or not to be of it.
    pub(super) is_of_mac: Option<bool>,
    /// The characters stand for something else.
    pub(super) is_special: bool,
    /// What stands behind the letters.
    pub(super) next: Option<u8>,
}

/// What the codes below the letters are.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Signs {
    /// Those of Word 97.
    #[default]
    Same,
    /// Those of Word 3 to 5 for the Macintosh.
    OfMac,
    /// Those of Word 1 and 2 for Windows, where two of them end a paragraph.
    OfWindows,
}

impl Signs {
    /// What stands for a code below the letters, with the byte behind it.
    fn unit(self, byte: u8, next: Option<u8>, is_special: bool) -> u16 {
        match (self, byte) {
            (Signs::OfMac, _) => sign_of_mac(byte, is_special),
            // The first of the two that end a paragraph, or a cell, shows nothing. One that ends none came from another system.
            (Signs::OfWindows, 0x0d) => {
                if next.is_none_or(|next| next < 0x20) {
                    0
                } else {
                    0x0b
                }
            }
            (Signs::OfWindows, 0x0a) => 0x0d,
            _ => byte.into(),
        }
    }
}

/// Reads letters by their fonts.
pub(super) struct Letters {
    /// The character set of the file.
    pub(super) usual: u16,
    /// That of Windows in the language of the file.
    windows: u16,
    /// That of each font that has its own.
    pub(super) pages: Vec<Option<u16>>,
    pub(super) signs: Signs,
    /// The characters from 0x80 on of sets with one byte for each, as they were made.
    known: Vec<(u16, Box<[u16; 128]>)>,
}

fn is_of_two_bytes(page: u16) -> bool {
    matches!(page, 932 | 936 | 949 | 950)
}

fn is_first_of_two(page: u16, byte: u8) -> bool {
    byte >= 0x81 && byte != 0xff && (page != 932 || !(0xa0..0xe0).contains(&byte) && byte < 0xfd)
}

impl Letters {
    /// For a file in a language, which may be of Word for the Macintosh.
    pub(super) fn new(language: u16, is_of_mac: bool) -> Letters {
        let windows = page_of_language(language);
        let usual = if is_of_mac { charset::MAC_ROMAN } else { windows };
        Letters { usual, windows, pages: Vec::new(), signs: Signs::Same, known: Vec::new() }
    }

    /// The character set of text in a font. Text can say that it is not of the kind of system that the file is of.
    fn page(&self, font: u16, is_of_mac: Option<bool>) -> u16 {
        let own = self.pages.get(usize::from(font)).copied().flatten();
        own.unwrap_or(match is_of_mac {
            Some(true) => charset::MAC_ROMAN,
            Some(false) => self.windows,
            None => self.usual,
        })
    }

    /// Puts letters behind others in UTF-16: always as many units as there were bytes, or pairs of these in text that `is_wide`.
    pub(super) fn put(&mut self, bytes: &[u8], is_wide: bool, look: LetterLook, out: &mut Vec<u8>) {
        let page = self.page(look.font, look.is_of_mac);
        if is_wide {
            self.put_pairs(bytes, page, out);
            return;
        }
        let signs = self.signs;
        if is_of_two_bytes(page) {
            put_mixed(page, bytes, signs, look.next, out);
            return;
        }
        let upper = self.upper(page);
        for (at, &byte) in bytes.iter().enumerate() {
            let next = bytes.get(at + 1).copied().or(look.next);
            let unit = match byte {
                ..0x20 => signs.unit(byte, next, look.is_special),
                _ => byte.checked_sub(0x80).map_or(byte.into(), |at| upper[usize::from(at)]),
            };
            out.extend(unit.to_le_bytes());
        }
    }

    fn upper(&mut self, page: u16) -> &[u16; 128] {
        let at = self.known.iter().position(|known| known.0 == page).unwrap_or_else(|| {
            let of = |at: usize| {
                let mut units = [0; 2];
                let text = charset::decode(page, &[at as u8 + 0x80]).into_owned();
                let unit = text.chars().next().map(|c| c.encode_utf16(&mut units).len());
                if unit == Some(1) { units[0] } else { 0xfffd }
            };
            self.known.push((page, Box::new(std::array::from_fn(of))));
            self.known.len() - 1
        });
        &self.known[at].1
    }

    /// Files of the East have two bytes for each character: the first of two is the upper one. With one of one byte that is a zero, or
    /// a space.
    fn put_pairs(&mut self, bytes: &[u8], page: u16, out: &mut Vec<u8>) {
        // The font of the West says nothing of what the others are.
        let east = self.pages.iter().copied().flatten().find(|&page| is_of_two_bytes(page));
        for &[low, high] in bytes.as_chunks::<2>().0 {
            let page =
                if is_of_two_bytes(page) || high < 0x80 && low < 0xa0 { page } else { east.unwrap_or(page) };
            let text = match (high, low) {
                (..0x80, ..0x80) => {
                    out.extend([low, 0]);
                    continue;
                }
                (..0x80, _) => charset::decode(page, &[low]).into_owned(),
                _ => charset::decode(page, &[high, low]).into_owned(),
            };
            let mut units = text.encode_utf16();
            let unit = units.next().filter(|_| units.next().is_none());
            out.extend(unit.unwrap_or(0xfffd).to_le_bytes());
        }
    }
}

/// What Word 3 to 5 for the Macintosh have below the letters. The numbers of notes have another code than later, and what are parts of
/// fields later are signs of the font for menus.
fn sign_of_mac(byte: u8, is_special: bool) -> u16 {
    match byte {
        // The ends of cells, paragraphs, lines, pages and columns, tabs, and the begin of a formula.
        0x06 | 0x07 | 0x09 | 0x0b..=0x0e => byte.into(),
        // No sign of Word, but text that came from another system ends lines with it.
        0x0a => 0x0b,
        0x01 if is_special => 1,
        0x05 if is_special => 2,
        _ if is_special => SIGN_OF_MAC + u16::from(byte),
        0x11..=0x14 => CHICAGO_SIGNS[usize::from(byte - 0x11)] as u16,
        0x1e | 0x1f => byte.into(),
        _ => 0,
    }
}

/// Text in which some characters have two bytes. Behind these is a zero, which shows nothing, so that all places stay.
fn put_mixed(page: u16, bytes: &[u8], signs: Signs, next: Option<u8>, out: &mut Vec<u8>) {
    let mut at = 0;
    while let Some(&byte) = bytes.get(at) {
        let len = if is_first_of_two(page, byte) && bytes.get(at + 1).is_some_and(|&next| next >= 0x30) {
            2
        } else {
            1
        };
        let mut units = [0_u16; 2];
        if byte < 0x80 {
            let next = bytes.get(at + 1).copied().or(next);
            units[0] = if byte < 0x20 { signs.unit(byte, next, false) } else { byte.into() };
        } else {
            let text = charset::decode(page, &bytes[at..at + len]);
            for (unit, own) in units.iter_mut().zip(text.encode_utf16()) {
                *unit = own;
            }
        }
        out.extend(units[..len].iter().flat_map(|unit| unit.to_le_bytes()));
        at += len;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(letters: &mut Letters, bytes: &[u8], is_wide: bool, font: u16) -> String {
        let mut out = Vec::new();
        letters.put(bytes, is_wide, LetterLook { font, ..LetterLook::default() }, &mut out);
        assert_eq!(out.len(), if is_wide { bytes.len() } else { 2 * bytes.len() });
        let units: Vec<u16> = out.as_chunks().0.iter().map(|unit| u16::from_le_bytes(*unit)).collect();
        String::from_utf16(&units).unwrap()
    }

    #[test]
    fn letters_by_their_fonts() {
        let mut letters = Letters::new(1031, false);
        letters.pages = [0, 204, 128, 77].map(page_of_charset).to_vec();
        assert_eq!(read(&mut letters, b"a\xe4\x96\r", false, 0), "aä–\r");
        assert_eq!(read(&mut letters, b"\xcf\xf0a", false, 1), "Прa");
        assert_eq!(read(&mut letters, b"\xe4", false, 3), "ä");
        // Two bytes for one, and one that is cut off.
        assert_eq!(read(&mut letters, b"a\x93\xfab\xb1", false, 2), "a日\0bｱ");
        assert_eq!(read(&mut letters, &[0x93], false, 2).chars().count(), 1);
        assert_eq!(read(&mut letters, &[0x61, 0, 0xfa, 0x93, 0xb1, 0, 0xb2, 0x20], true, 2), "a日ｱｲ");
        // A font that the file does not have.
        assert_eq!(read(&mut letters, b"\xe4", false, 9), "ä");
        // On the Macintosh; and text there that says that it is not.
        let mut letters = Letters { pages: letters.pages, ..Letters::new(1031, true) };
        assert_eq!((letters.page(3, None), letters.page(1, None)), (charset::MAC_ROMAN, 1251));
        assert_eq!(
            (letters.page(0, Some(false)), read(&mut letters, b"\x8a", false, 0).as_str()),
            (1252, "ä")
        );
    }

    #[test]
    fn sets_of_languages() {
        let sets = [1033, 1049, 1029, 1037, 0x0c1a, 0x041a].map(page_of_language);
        assert_eq!(sets, [1252, 1251, 1250, 1255, 1251, 1250]);
        assert!(is_from_right_to_left(1037) && !is_from_right_to_left(1043));
    }
}
