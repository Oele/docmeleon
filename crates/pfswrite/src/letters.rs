//! Letters with their looks, and the set they are in.

use docmeleon_packing::charset;

/// How a letter looks.
pub(crate) const UNDERLINE: u8 = 1;
pub(crate) const BOLD: u8 = 1 << 1;
pub(crate) const ITALIC: u8 = 1 << 2;
pub(crate) const SUPER: u8 = 1 << 3;
pub(crate) const SUB: u8 = 1 << 4;
/// Something that this library does not know.
pub(crate) const OTHER: u8 = 1 << 5;

/// A letter as the file has it, with its look.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Cell {
    pub(crate) byte: u8,
    pub(crate) look: u8,
}

impl Cell {
    /// A space of which nothing is seen.
    pub(crate) fn is_white(self) -> bool {
        self.byte == b' ' && self.look & UNDERLINE == 0
    }
}

/// The set of a file. The programs used that of the PC, but took texts of Windows and of the net as they were.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Set {
    #[default]
    Dos,
    Windows,
}

impl Set {
    /// The character of a byte.
    pub(crate) fn character(self, byte: u8) -> char {
        if byte < 0x80 {
            return char::from(byte);
        }
        let page = if self == Set::Dos { 437 } else { charset::WINDOWS_WEST };
        charset::decode(page, &[byte]).chars().next().unwrap_or(charset::UNKNOWN)
    }
}

/// Finds out in which set a text is by where its letters above 7f stand.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Finder {
    dos: usize,
    windows: usize,
}

impl Finder {
    pub(crate) fn line(&mut self, cells: &[Cell]) {
        let byte = |at: Option<usize>| at.and_then(|at| cells.get(at)).map_or(b' ', |cell| cell.byte);
        for at in 0..cells.len() {
            let [before, this, after] = [at.checked_sub(1), Some(at), Some(at + 1)].map(byte);
            if this < 0x80 {
                continue;
            }
            if before == this && this == after {
                // A line, or a shade: no word has the same letter three times.
                self.dos += 1;
                continue;
            }
            let [dos, windows] = [Set::Dos, Set::Windows]
                .map(|set| is_in_place(set.character(before), set.character(this), set.character(after)));
            self.dos += usize::from(dos && !windows);
            self.windows += usize::from(windows && !dos);
        }
    }

    pub(crate) fn set(self) -> Set {
        if self.windows > self.dos { Set::Windows } else { Set::Dos }
    }
}

/// Whether a character can stand between two others in a word or beside one.
fn is_in_place(before: char, this: char, after: char) -> bool {
    let is_letter = |c: char| c.is_alphabetic() && c < '\u{250}' && !matches!(c, 'ª' | 'º' | 'µ');
    let around = [is_letter(before), is_letter(after)];
    match this {
        _ if this.is_control() => false,
        '’' | '‘' => true,
        _ if !is_letter(this) => around != [true, true],
        // These are words.
        'à' | 'è' | 'é' | 'ò' | 'ó' | 'á' | 'À' | 'È' | 'É' if around == [false, false] => true,
        _ if around == [false, false] => false,
        _ if this.is_uppercase() => !before.is_lowercase(),
        _ => !after.is_uppercase(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn set(text: &[u8]) -> Set {
        let cells: Vec<_> = text.iter().map(|&byte| Cell { byte, look: 0 }).collect();
        let mut finder = Finder::default();
        finder.line(&cells);
        finder.set()
    }

    #[test]
    fn the_set_of_a_text() {
        assert_eq!(set(b"plain"), Set::Dos);
        // Spanish, a frame, and Greek between German.
        assert_eq!(set(b"\xa8Qu\x82 es la programaci\xa2n?"), Set::Dos);
        assert_eq!(set(b"\xda\xc4\xc4\xc4\xc4\xbf \xb3 a \xb3"), Set::Dos);
        assert_eq!(set(b"M\x81nchen, 5 \xe6m"), Set::Dos);
        assert_eq!(set(b"30\xf8 and 1\xab"), Set::Dos);
        // The same words, and the quotes of Windows.
        assert_eq!(set(b"\xbfQu\xe9 es la programaci\xf3n?"), Set::Windows);
        assert_eq!(set(b"M\xfcnchen"), Set::Windows);
        assert_eq!(set(b"\x93It\x92s here.\x94 \x96 So"), Set::Windows);
    }
}
