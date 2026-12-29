//! The letters of a line, and how wide they are.

use docmeleon_core::{Length, Unit};
use docmeleon_text::CharProps;

/// The signs that an Apple II shows for the codes 40 to 5F in its second set of characters (MouseText), of which files have the codes
/// C0 to DF. The Apple IIGS has other ones for 46 and 47 than those before it; what files have there fits its own.
const SIGNS: [char; 32] = [
    '\u{f8ff}',
    '\u{f8ff}',
    '\u{1fbb0}',
    '\u{231b}',
    '\u{2713}',
    '\u{1fbb1}',
    '\u{1fbb4}',
    '\u{1fb81}',
    '\u{2190}',
    '\u{2026}',
    '\u{2193}',
    '\u{2191}',
    '\u{2594}',
    '\u{21b2}',
    '\u{2589}',
    '\u{1fbb5}',
    '\u{1fbb6}',
    '\u{1fbb7}',
    '\u{1fbb8}',
    '\u{2500}',
    '\u{1fb7c}',
    '\u{2192}',
    '\u{2592}',
    '\u{1fb90}',
    '\u{1fbb9}',
    '\u{1fbba}',
    '\u{2595}',
    '\u{25c6}',
    '\u{1fb80}',
    '\u{1fbbb}',
    '\u{1fbbc}',
    '\u{258f}',
];

/// The letters that a French Apple II shows for some codes of ASCII. It has signs of its own for `#`, `[`, `]` and `~` as well, but
/// files use those for what ASCII has there.
const FRENCH: [(char, char); 5] = [('@', 'à'), ('\\', 'ç'), ('{', 'é'), ('|', 'ù'), ('}', 'è')];

/// The letter of a code from 20 on. Those above 80 are inverse ones on the screen, or signs.
pub(crate) fn letter(code: u8, is_french: bool) -> char {
    let letter = match code {
        0x80..=0x9f => (code - 0x40).into(),
        0xc0..=0xdf => return SIGNS[usize::from(code - 0xc0)],
        _ => (code & 0x7f).into(),
    };
    match FRENCH.iter().find(|(own, _)| is_french && *own == letter) {
        Some(&(_, french)) => french,
        None => letter,
    }
}

/// Whether a code is a letter with its colours turned around on the screen.
pub(crate) fn is_inverse(code: u8) -> bool {
    code >= 0x80 && !(0xc0..=0xdf).contains(&code)
}

/// How many letters there are to an inch.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct Pitch(u8);

impl Pitch {
    pub(crate) const USUAL: Pitch = Pitch(10);

    /// The program takes 4 to 24.
    pub(crate) fn of(per_inch: u8) -> Pitch {
        if per_inch == 0 { Pitch::USUAL } else { Pitch(per_inch.clamp(4, 24)) }
    }

    /// So many letters.
    pub(crate) fn letters(self, count: usize) -> Length {
        Length::new(count as i64, Unit::per_inch(self.0.into()))
    }

    /// Courier with letters that wide. Wide ones are not higher on a printer, so they are set further apart here.
    pub(crate) fn chars(self) -> CharProps {
        /// The size of Courier with ten letters to an inch, in half points.
        const SIZE: i64 = 24;
        let size = (SIZE * 10 / i64::from(self.0)).min(SIZE);
        // A letter of Courier is 0.6 of its size wide, so that is 6 twips for each half point.
        let twips = self.letters(1).in_units(Unit::TWIP) - 6 * size;
        let twips = if twips > 1 { twips } else { 0 };
        CharProps {
            size: Some(Length::new(size, Unit::HALF_POINT)),
            spacing: Some(Length::twips(twips)),
            ..CharProps::default()
        }
    }
}
