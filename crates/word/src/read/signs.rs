//! Fonts that have signs in the place of letters. A document has these signs at U+F000 and up, each by its code in the font.

use docmeleon_packing::{charset, windows_font};

/// Whether Word shows signs for the letters in a font, by its name.
pub fn has_signs(font: &str) -> bool {
    windows_font::has_signs(font.trim())
}

/// The sign that a letter in such a font is. Others, such as a dash, the font does not have.
pub fn sign(c: char) -> char {
    match c {
        '\u{21}'..='\u{ff}' => own(c.into()).unwrap_or(c),
        _ => c,
    }
}

/// The same in a file with text in bytes, which are the letters of Windows in the West.
pub fn sign_of_byte(c: char) -> char {
    match charset::windows_west(c) {
        Some(code @ 0x21..) => own(code.into()).unwrap_or(c),
        _ => c,
    }
}

/// What a code in a font shows: a sign if the font has signs, or if the code is one of theirs. None if it shows nothing.
pub fn by_code(code: u32, has_signs: bool) -> Option<char> {
    match code {
        0x80..=0x9f if has_signs => own(code),
        _ => {
            let c = char::from_u32(code).filter(|c| !c.is_control())?;
            Some(if has_signs { sign(c) } else { c })
        }
    }
}

fn own(code: u32) -> Option<char> {
    char::from_u32(0xf000 + code)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn signs_by_their_codes() {
        let letters = ['a', '\u{201c}', ' ', 'ж'];
        assert_eq!(letters.map(sign), ['\u{f061}', '\u{201c}', ' ', 'ж']);
        assert_eq!(letters.map(sign_of_byte), ['\u{f061}', '\u{f093}', ' ', 'ж']);
        let own = [0x61, 0x93, 0x07, 0xf0b7].map(|code| by_code(code, true));
        assert_eq!(own, [Some('\u{f061}'), Some('\u{f093}'), None, Some('\u{f0b7}')]);
        let others = [0x61, 0x93, 0xf0b7].map(|code| by_code(code, false));
        assert_eq!(others, [Some('a'), None, Some('\u{f0b7}')]);
        assert!(has_signs("Marlett ") && has_signs("wingdings") && !has_signs("Arial"));
    }
}
