//! Fonts, which files have by the numbers that IBM gave them.

use docmeleon_core::Length;
use docmeleon_text::{Font, FontFamily};

use crate::codes::word;
use crate::letters::width;

/// A font as a file has it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct FontId {
    number: u16,
    /// How wide a letter is, in 1440ths of an inch, or a space if they are not all as wide.
    width: u16,
    spacing: Spacing,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Spacing {
    /// All letters are as wide.
    Fixed,
    /// Each letter is some sixtieths of an inch wide, the same for all fonts of this kind.
    Mixed,
    /// The letters of printed books.
    Typographic,
}

impl Default for FontId {
    /// Courier with ten letters to an inch.
    fn default() -> FontId {
        FontId { number: COURIER, width: 144, spacing: Spacing::Fixed }
    }
}

const COURIER: u16 = 11;
/// Most fonts of these programs are gone. These have letters like theirs.
const FIXED: &str = "Courier New";
const PROPORTIONAL: &str = "Times New Roman";

/// What stands behind the name of a font that is always bold or italic.
const BOLD: u8 = 1;
const ITALIC: u8 = 2;

/// Names of fonts by their numbers: from IBM's description of the format, and later ones from its manuals of printers.
const NAMES: [(u16, &str, u8); 82] = [
    (1, "Advocate", 0),
    (2, "Delegate", 0),
    (3, "OCR-B", 0),
    (4, "Polygo Pica", 0),
    (5, "Orator", 0),
    (6, "Light Italic", ITALIC),
    (7, "OCR-M", 0),
    (8, "Scribe", 0),
    (9, "Large Pica", 0),
    (COURIER, FIXED, 0),
    (12, "Prestige Pica", 0),
    (13, "Artisan", 0),
    (14, "Manifold", 0),
    (15, "Bookface Academic", 0),
    (16, "Latin", 0),
    (18, FIXED, ITALIC),
    (19, "OCR-A", 0),
    (20, "Pica", 0),
    (23, "Light Italic", ITALIC),
    (25, "Presentor", 0),
    (26, "Matrix Gothic", 0),
    (38, "Orator", BOLD),
    (39, "Gothic", BOLD),
    (40, "Gothic", 0),
    (46, FIXED, BOLD),
    (66, "Gothic", 0),
    (68, "Gothic", ITALIC),
    (69, "Gothic", BOLD),
    (80, "Scribe", 0),
    (81, "Artisan", 0),
    (82, "Auto Elite", 0),
    (83, "Elite", 0),
    (84, "Script", 0),
    (85, FIXED, 0),
    (86, "Prestige Elite", 0),
    (87, "Letter Gothic", 0),
    (88, "Latin", 0),
    (89, "Large Elite", 0),
    (90, "Dual Gothic", 0),
    (91, "Light Italic", ITALIC),
    (92, FIXED, ITALIC),
    (93, "Polygo Elite", 0),
    (94, "Diplomat", 0),
    (95, "Adjutant", 0),
    (96, "Olde World", 0),
    (97, "Light Italic", ITALIC),
    (110, "Letter Gothic", BOLD),
    (111, "Prestige Elite", BOLD),
    (112, "Prestige Elite", ITALIC),
    (155, "Boldface", BOLD | ITALIC),
    (156, "Thesis", 0),
    (157, "Title", 0),
    (158, "Modern", 0),
    (159, "Boldface", BOLD),
    (160, "Essay", 0),
    (161, "Arcadia", 0),
    (162, "Essay", ITALIC),
    (163, "Essay", BOLD),
    (164, "Prestige", 0),
    (165, "Latin", 0),
    (173, "Essay Light", 0),
    (204, "Matrix Gothic", 0),
    (221, "Prestige", 0),
    (222, "Gothic", 0),
    (223, FIXED, 0),
    (225, "Scribe", 0),
    (230, "Gothic", 0),
    (244, FIXED, 0),
    (245, FIXED, BOLD),
    (252, FIXED, 0),
    (253, FIXED, BOLD),
    (254, FIXED, 0),
    (256, "Prestige", 0),
    (281, "Gothic Text", 0),
    (290, "Gothic Text", 0),
    (751, "Sonoran Serif", 0),
    (1051, "Sonoran Serif", 0),
    (1056, "Sonoran Serif", ITALIC),
    (1351, "Sonoran Serif", 0),
    (1653, "Sonoran Serif", BOLD),
    (1803, "Sonoran Serif", BOLD),
    (2103, "Sonoran Serif", BOLD),
];

impl FontId {
    /// The font from its number, the width and the kind at a place in data. `None` if there is none.
    pub(crate) fn read(data: &[u8], at: usize) -> Option<FontId> {
        let (number, width) = (word(data, at)?, word(data, at + 2)?);
        let spacing = match data.get(at + 4)? {
            2 => Spacing::Mixed,
            3 => Spacing::Typographic,
            _ => Spacing::Fixed,
        };
        (width > 0).then_some(FontId { number, width, spacing })
    }

    fn entry(self) -> Option<&'static (u16, &'static str, u8)> {
        NAMES.binary_search_by_key(&self.number, |entry| entry.0).ok().map(|at| &NAMES[at])
    }

    /// Whether the font of this number is known here.
    pub(crate) fn is_known(self) -> bool {
        self.number == 0 || self.entry().is_some()
    }

    pub(crate) fn name(self) -> &'static str {
        self.entry()
            .map_or(if self.spacing == Spacing::Fixed { FIXED } else { PROPORTIONAL }, |entry| entry.1)
    }

    pub(crate) fn is_bold(self) -> bool {
        self.entry().is_some_and(|entry| entry.2 & BOLD != 0)
    }

    pub(crate) fn is_italic(self) -> bool {
        self.entry().is_some_and(|entry| entry.2 & ITALIC != 0)
    }

    /// The size, which files do not say.
    pub(crate) fn size(self) -> Length {
        let width = i64::from(self.width);
        match self.spacing {
            // A letter of a typewriter is six tenths of its size wide. Not larger than that, or full lines would not fit.
            Spacing::Fixed => Length::points((width / 6).clamp(4, 288)).scaled(1, 2),
            Spacing::Mixed => Length::points(12),
            Spacing::Typographic => Length::points(((2 * width + 6) / 13).clamp(4, 144)),
        }
    }

    /// The width of a space, by which columns are counted, in 1440ths of an inch.
    pub(crate) fn column(self) -> i64 {
        self.width.into()
    }

    /// About how much room letters take, in 1440ths of an inch.
    pub(crate) fn room(self, letters: &[u8]) -> i64 {
        match self.spacing {
            Spacing::Fixed => i64::from(self.width).saturating_mul(letters.len() as i64),
            Spacing::Mixed => letters.iter().map(|&byte| width(byte)).sum(),
            // The same letters, but the space of a font of twelve points is 78 wide and not 120.
            Spacing::Typographic => {
                let all: i64 = letters.iter().map(|&byte| width(byte)).sum();
                all.saturating_mul(self.width.into()) / 96
            }
        }
    }

    /// Its letters have widths of their own, which are not known.
    pub(crate) fn is_typographic(self) -> bool {
        self.spacing == Spacing::Typographic
    }

    /// What is known of the font beside its name, for programs that do not have it.
    pub(crate) fn about(self) -> Font {
        let is_fixed = self.spacing == Spacing::Fixed;
        let (family, other) =
            if is_fixed { (FontFamily::Modern, FIXED) } else { (FontFamily::Roman, PROPORTIONAL) };
        let name = self.name();
        Font {
            name: name.into(),
            family,
            is_fixed: Some(is_fixed),
            other: (name != other).then(|| other.into()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_and_widths() {
        assert!(NAMES.is_sorted_by_key(|entry| entry.0));
        let of = |number: u16, width: u16, spacing: u8| {
            let data = [number.to_be_bytes().as_slice(), &width.to_be_bytes(), &[spacing]].concat();
            let font = FontId::read(&data, 0).expect("a font");
            (font.name(), font.size().in_units(docmeleon_core::Unit::HALF_POINT), font.is_bold())
        };
        assert_eq!(of(11, 144, 1), ("Courier New", 24, false));
        assert_eq!(of(87, 120, 1), ("Letter Gothic", 20, false));
        assert_eq!(of(245, 288, 1), ("Courier New", 48, true));
        assert_eq!(of(201, 111, 1), ("Courier New", 18, false));
        assert_eq!(of(159, 120, 2), ("Boldface", 24, true));
        assert_eq!(of(751, 54, 3), ("Sonoran Serif", 16, false));
        assert_eq!(of(1051, 66, 3), ("Sonoran Serif", 20, false));
        assert_eq!(of(1351, 78, 3), ("Sonoran Serif", 24, false));
        assert_eq!(FontId::read(&[0, 11, 0, 0, 1], 0), None);
        assert_eq!(FontId::read(&[0, 11, 0, 144], 0), None);
        let small = FontId { number: 1051, width: 66, spacing: Spacing::Typographic };
        assert_eq!((small.room(b"\x40"), FontId::default().room(b"\x40\x40")), (82, 288));
    }
}
