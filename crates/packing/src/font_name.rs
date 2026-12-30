//! Names of fonts that say how the letters look, as in OS/2 and those of Bitstream: "Helvetica Bold Italic".

use crate::windows_font;

/// A font by such a name.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Face {
    /// The name without what it says of the look.
    pub family: String,
    /// Whether it is bold.
    pub is_bold: bool,
    /// Whether it is italic, or oblique.
    pub is_italic: bool,
    /// Whether its letters are signs.
    pub has_signs: bool,
}

/// What a name says.
pub fn face(name: &str) -> Face {
    let mut rest = name.trim();
    let (mut is_bold, mut is_italic) = (false, false);
    loop {
        let ends_with = |end: &str| rest.strip_suffix(end).map(str::trim_end).filter(|rest| !rest.is_empty());
        if let Some(short) = ends_with(" Bold") {
            (rest, is_bold) = (short, true);
        } else if let Some(short) = ends_with(" Italic").or_else(|| ends_with(" Oblique")) {
            (rest, is_italic) = (short, true);
        } else {
            break;
        }
    }
    // The upright one of Times and others: "Times Roman", but not "Times New Roman".
    if let Some(short) = rest.strip_suffix(" Roman").filter(|short| !short.ends_with(" New")) {
        rest = short;
    }
    Face { family: rest.to_owned(), is_bold, is_italic, has_signs: windows_font::has_signs(rest) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_of_fonts() {
        let of = |name: &str| {
            let face = face(name);
            (face.family, face.is_bold, face.is_italic)
        };
        assert_eq!(of("Helvetica Bold Italic"), ("Helvetica".into(), true, true));
        assert_eq!(of("Courier Oblique"), ("Courier".into(), false, true));
        assert_eq!(of("Times New Roman Bold"), ("Times New Roman".into(), true, false));
        assert_eq!(of("Dutch 801 Roman"), ("Dutch 801".into(), false, false));
        assert_eq!(of("Times Roman"), ("Times".into(), false, false));
        assert_eq!(of(" Bold"), ("Bold".into(), false, false));
        assert!(face("ZapfDingbats").has_signs);
    }
}
