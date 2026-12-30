//! What programs for the Amiga share beside the chunks of their files (see [`iff`](crate::iff)): the bits of a style as its system has
//! them, and what is known of its fonts by their names.

/// The bits of a style.
pub const UNDERLINED: u8 = 1;
/// The same.
pub const BOLD: u8 = 2;
/// The same.
pub const ITALIC: u8 = 4;
/// The same: letters that are wider.
pub const EXTENDED: u8 = 8;

/// What is known of a font.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Font {
    /// Whether all its letters are as wide as each other.
    pub is_fixed: bool,
    /// A font of today that looks like it.
    pub like: &'static str,
}

/// How the names of fonts begin, in small letters and without spaces, and which font of today is like them: that of the system, those that
/// printers have, those of Agfa Compugraphic that came with later systems and with programs, and those of SoftWood.
const FONTS: [(&str, Font); 10] = [
    ("topaz", Font { is_fixed: true, like: "Courier New" }),
    ("pica", Font { is_fixed: true, like: "Courier New" }),
    ("elite", Font { is_fixed: true, like: "Courier New" }),
    ("cgtimes", Font { is_fixed: false, like: "Times New Roman" }),
    ("cgtriumvirate", Font { is_fixed: false, like: "Arial" }),
    ("cgpalacio", Font { is_fixed: false, like: "Palatino Linotype" }),
    ("shannon", Font { is_fixed: false, like: "Arial" }),
    ("softsans", Font { is_fixed: false, like: "Arial" }),
    ("softserif", Font { is_fixed: false, like: "Times New Roman" }),
    ("nimbusroman", Font { is_fixed: false, like: "Times New Roman" }),
];

/// What is known of the font with this name.
pub fn font(name: &str) -> Option<Font> {
    let letters = name.chars().filter(|letter| *letter != ' ').take(20);
    let small: String = letters.map(|letter| letter.to_ascii_lowercase()).collect();
    FONTS.iter().find(|(start, _)| small.starts_with(start)).map(|(_, font)| *font)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fonts_by_name() {
        let like = |name: &str| font(name).map(|font| font.like);
        assert_eq!(like("topaz"), Some("Courier New"));
        assert_eq!(like("Pica Wide"), Some("Courier New"));
        assert_eq!(like("CG Times"), Some("Times New Roman"));
        assert_eq!(like("CGTimes"), Some("Times New Roman"));
        assert_eq!(like("Helvetica"), None);
        assert_eq!(like(""), None);
    }
}
