//! Fonts, which files have by number. The first digit of it is the maker, and the others are the same for all makers.

use docmeleon_text::{Font, FontFamily};

use crate::letters::{Letter, letter};

/// The fonts that came with the system, which all but few letters are in, are like these. They are long gone.
const ROMAN: &str = "Times New Roman";
const SANS: &str = "Arial";
const MONO: &str = "Courier New";
/// And these have signs.
const SYMBOL: &str = "Symbol";
const DINGBATS: &str = "Zapf Dingbats";

/// Names of others.
const NAMES: [(u16, &str); 139] = [
    (0x001, "Century Schoolbook"),
    (0x002, "Bodoni"),
    (0x003, "Glypha"),
    (0x004, "Garamond"),
    (0x005, "Bembo"),
    (0x006, "University Roman"),
    (0x008, "Berkeley Old Style"),
    (0x009, "Goudy Old Style"),
    (0x00a, "Palatino"),
    (0x00b, "Accolade"),
    (0x00c, "Albertus"),
    (0x00d, "Cochin"),
    (0x00e, "Nicolas Cochin"),
    (0x010, "Americana"),
    (0x011, "Aster"),
    (0x016, "Baskerville"),
    (0x018, "Bookman"),
    (0x01a, "Caslon"),
    (0x01b, "Adobe Caslon"),
    (0x01d, "Centennial"),
    (0x01e, "Century"),
    (0x01f, "Century Old Style"),
    (0x020, "Cheltenham"),
    (0x021, "Clarendon"),
    (0x022, "Clearface"),
    (0x023, "Concorde"),
    (0x026, "Corona"),
    (0x027, "Cushing"),
    (0x02d, "Egyptienne"),
    (0x02f, "Esprit"),
    (0x030, "Excelsior"),
    (0x031, "Fenice"),
    (0x032, "Friz Quadrata"),
    (0x033, "Galliard"),
    (0x035, "Goudy"),
    (0x036, "Hawthorn"),
    (0x03a, "Italia"),
    (0x03c, "Janson"),
    (0x03e, "Korinna"),
    (0x040, "Life"),
    (0x041, "Lubalin Graph"),
    (0x042, "Lucida"),
    (0x047, "Melior"),
    (0x048, "Memphis"),
    (0x04a, "Messidor"),
    (0x04b, "Minister"),
    (0x04d, "Modern No. 216"),
    (0x050, "Nimrod"),
    (0x051, "Novarese"),
    (0x053, "Perpetua"),
    (0x054, "Plantin"),
    (0x057, "Raleigh"),
    (0x059, "Rockwell"),
    (0x05b, "Sabon"),
    (0x05d, "Serifa"),
    (0x05f, "Souvenir"),
    (0x060, "Stempel Schneidler"),
    (0x061, "Stone Informal"),
    (0x062, "Stone Serif"),
    (0x064, "Stymie"),
    (0x065, "Swift"),
    (0x067, "Tiffany"),
    (0x069, "Times New Roman"),
    (0x06c, "Utopia"),
    (0x06d, "Veljovic"),
    (0x071, "Weidemann"),
    (0x072, "Weiss"),
    (0x073, "Windsor"),
    (0x075, "Zapf Book"),
    (0x076, "Zapf International"),
    (0x077, "Adobe Garamond"),
    (0x078, "Trajan"),
    (0x079, "Charlemagne"),
    (0x07a, "Belwe"),
    (0x07b, "Bauer Bodoni"),
    (0x07d, "Granjon"),
    (0x201, "Frutiger"),
    (0x202, "Eurostile"),
    (0x204, "Franklin Gothic"),
    (0x205, "Univers"),
    (0x206, "Avenir"),
    (0x207, "Akzidenz Grotesk"),
    (0x209, "Alternate Gothic"),
    (0x20a, "Antique Olive"),
    (0x20c, "Avant Garde"),
    (0x20d, "Benguiat Gothic"),
    (0x20f, "Britannic"),
    (0x212, "Optima"),
    (0x214, "Compacta"),
    (0x217, "Eras"),
    (0x21b, "Folio"),
    (0x21c, "Futura"),
    (0x21e, "Gill Sans"),
    (0x220, "Goudy Sans"),
    (0x222, "Helvetica"),
    (0x223, "Neue Helvetica"),
    (0x226, "Kabel"),
    (0x228, "Lucida Sans"),
    (0x22c, "News Gothic"),
    (0x22e, "OCR-A"),
    (0x22f, "OCR-B"),
    (0x234, "Serif Gothic"),
    (0x235, "Stone Sans"),
    (0x236, "Syntax"),
    (0x23b, "Industria"),
    (0x400, "Zapf Chancery"),
    (0x401, "Vivaldi"),
    (0x402, "Brush Script"),
    (0x403, "Park Avenue"),
    (0x404, "Kaufmann"),
    (0x405, "Commercial Script"),
    (0x407, "Mistral"),
    (0x410, "Freestyle Script"),
    (0x426, "Roman Script"),
    (0x42b, "Tekton"),
    (0x42c, "Lithos"),
    (0x600, "Broadway"),
    (0x601, "Old English"),
    (0x602, "Stencil"),
    (0x603, "Copperplate"),
    (0x604, "Cooper Black"),
    (0x605, "Blippo Black"),
    (0x606, "Balloon"),
    (0x607, "LCD"),
    (0x60a, "Hobo"),
    (0x60e, "Algerian"),
    (0x60f, "Arnold Böcklin"),
    (0x613, "Bauhaus"),
    (0x618, "Block"),
    (0x625, "City"),
    (0x62e, "Dom Casual"),
    (0x633, "Fette Fraktur"),
    (0x654, "Peignot"),
    (0x656, "Playbill"),
    (0x65e, "Revue"),
    (0x66b, "Stop"),
    (0xa01, "American Typewriter"),
    (0xa02, "Prestige Elite"),
    (0xa03, "Letter Gothic"),
];

/// What the name of a font became.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Name {
    pub(crate) name: &'static str,
    /// It is not the one that the document asks for.
    pub(crate) is_other: bool,
    pub(crate) has_signs: bool,
}

pub(crate) fn name(number: u16) -> Name {
    let (maker, family) = (number >> 12, number & 0xfff);
    let known = (1..=3).contains(&maker).then(|| {
        let signs = match family {
            0x800 => Some(SYMBOL),
            0x801 | 0x802 => Some(DINGBATS),
            _ => None,
        };
        let name = || NAMES.binary_search_by_key(&family, |known| known.0).ok().map(|at| NAMES[at].1);
        signs.map(|name| (name, true)).or_else(|| name().map(|name| (name, false)))
    });
    match known.flatten() {
        Some((name, has_signs)) => Name { name, is_other: false, has_signs },
        None => Name { name: like(family).1, is_other: true, has_signs: false },
    }
}

/// What kind of font a number is for, and one that all systems have.
fn like(family: u16) -> (FontFamily, &'static str) {
    match family >> 9 {
        1 => (FontFamily::Swiss, SANS),
        2 => (FontFamily::Script, ROMAN),
        3 => (FontFamily::Decorative, ROMAN),
        5 => (FontFamily::Modern, MONO),
        _ => (FontFamily::Roman, ROMAN),
    }
}

/// What a document says of a font that the reader's system may not have.
pub(crate) fn about(number: u16) -> Option<Font> {
    let Name { name, is_other: false, has_signs: false } = name(number) else { return None };
    let (family, other) = like(number & 0xfff);
    let is_fixed = Some(family == FontFamily::Modern);
    Some(Font { name: name.into(), family, is_fixed, other: (name != other).then(|| other.into()) })
}

/// The letter of a byte in a font with signs, which has a place of its own in this library.
pub(crate) fn sign(byte: u8) -> Letter {
    match letter(byte) {
        Letter::Text(_) | Letter::Unknown if byte >= 0x20 => {
            char::from_u32(0xf000 + u32::from(byte)).map_or(Letter::Unknown, Letter::Text)
        }
        other => other,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_by_number() {
        assert!(NAMES.is_sorted_by(|a, b| a.0 < b.0));
        let name = |number| name(number).name;
        assert_eq!([0x1000, 0x1200, 0x1a00].map(name), [ROMAN, SANS, MONO]);
        assert_eq!([0x1604, 0x2222, 0x3800].map(name), ["Cooper Black", "Helvetica", SYMBOL]);
        assert_eq!([0xd050, 0x0200, 0x5a07].map(name), [ROMAN, SANS, MONO]);
        assert_eq!(sign(b'a'), Letter::Text('\u{f061}'));
        assert_eq!(sign(b'\t'), Letter::Tab);
    }
}
