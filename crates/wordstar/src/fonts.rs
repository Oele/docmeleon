//! The fonts and the colours that WordStar has numbers for.

use docmeleon_core::Rgb;

use crate::Font;

/// The names of WordStar's typestyles, by their numbers.
const NAMES: [&str; 245] = [
    "Line Printer",
    "Pica",
    "Elite",
    "Courier",
    "Helvetica",
    "Times Roman",
    "Gothic",
    "Script",
    "Prestige",
    "Caslon",
    "Orator",
    "Presentations",
    "Helvetica Condensed",
    "Serifa",
    "Blippo",
    "Windsor",
    "Century",
    "Zapf Humanist",
    "Garamond",
    "Cooper",
    "Coronet",
    "Broadway",
    "Bodoni",
    "Century Schoolbook",
    "University Roman",
    "Helvetica Outline",
    "Peignot",
    "Clarendon",
    "Stick",
    "HP-GL Drafting",
    "HP-GL Spline",
    "Times",
    "HP LaserJet Soft Font",
    "Borders",
    "Uncle Sam Open",
    "Raphael",
    "Uncial",
    "Manhattan",
    "Dom Casual",
    "Old English",
    "Triumvirate Condensed",
    "Triumvirate Ultra Compressed",
    "Trade Gothic Extra Condensed",
    "American Classic",
    "Globe Gothic Outline",
    "Univers Condensed",
    "Univers",
    "Times Roman Condensed",
    "Prestige Elite",
    "Optima",
    "Aachen",
    "American Typewriter",
    "Avant Garde",
    "Benguiat",
    "Brush Script",
    "Carta",
    "Centennial",
    "Cheltenham",
    "Franklin Gothic",
    "Freestyle Script",
    "Friz Quadrata",
    "Futura",
    "Galliard",
    "Glypha",
    "Goudy",
    "Hobo",
    "Lubalin Graph",
    "Lucida",
    "Lucida Math",
    "Machine",
    "Melior",
    "New Baskerville",
    "New Century Schoolbook",
    "News Gothic",
    "Palatino",
    "Park Avenue",
    "Revue",
    "Sonata",
    "Stencil",
    "Souvenir",
    "Trump Mediaeval",
    "Zapf Chancery",
    "Zapf Dingbats",
    "Stone",
    "Century Old Style",
    "Corona",
    "Goudy Old Style",
    "Excelsior",
    "Futura Condensed",
    "Helvetica Compressed",
    "Helvetica Extra Compressed",
    "Helvetica Narrow",
    "Helvetica Ultra Compressed",
    "Korinna Kursiv",
    "Lucida Sans",
    "Memphis",
    "Stone Informal",
    "Stone Sans",
    "Stone Serif",
    "PostScript",
    "NPS Utility",
    "NPS Draft",
    "NPS Correspondence",
    "NPS Sans Serif Quality",
    "NPS Serif Quality",
    "PS Utility",
    "PS Draft",
    "PS Correspondence",
    "PS Sans Serif Quality",
    "PS Serif Quality",
    "Download",
    "NPS ECS Quality",
    "PS Plastic",
    "PS Metal",
    "Cloister Black",
    "Gill Sans",
    "Rockwell",
    "Tiffany",
    "Clearface",
    "Amelia",
    "Handel Gothic",
    "Orator SC",
    "Outline",
    "Bookman Light",
    "Humanist",
    "Swiss Narrow",
    "Zapf Calligraphic",
    "Spreadsheet",
    "Brougham",
    "Anelia",
    "Letter Gothic",
    "Boldface",
    "High Density",
    "High Speed",
    "Super Focus",
    "Swiss Outline",
    "Swiss Display",
    "Momento Outline",
    "Courier Italic",
    "Text Light",
    "Momento Heavy",
    "Barcode",
    "EAN/UPC",
    "Math 7",
    "Math 8",
    "Swiss",
    "Dutch",
    "Trend",
    "Holsatia",
    "Serif",
    "Bandit",
    "Bookman",
    "Casual",
    "Dot",
    "EDP",
    "Extended Graphics",
    "Garland",
    "PC Line",
    "HP Line",
    "Hamilton",
    "Korinna",
    "Line Draw",
    "Modern",
    "Momento",
    "MX",
    "PC",
    "Pi",
    "Profile",
    "Q-Format",
    "Rule",
    "SB",
    "Taylor",
    "Text",
    "APL",
    "Artisan",
    "Triumvirate",
    "Chart",
    "Classic",
    "Data",
    "Document",
    "Emperor",
    "Essay",
    "Forms",
    "Facet",
    "Microstyle",
    "OCR-A",
    "OCR-B",
    "Apollo",
    "Math",
    "Scientific",
    "Sonoran",
    "Square 3",
    "Symbol",
    "Tempora",
    "Title",
    "Titan",
    "Theme",
    "Tax Line Draw",
    "Vintage",
    "XCP",
    "Eletto",
    "EST Elite",
    "Idea",
    "Italico",
    "Kent",
    "Mikron",
    "Notizia",
    "Roma",
    "Presentor",
    "Victoria",
    "Draft Italic",
    "PS Capita",
    "Quality Italic",
    "Antique Olive",
    "Bauhaus",
    "Eras",
    "Mincho",
    "Serif Gothic",
    "Signet Roundhand",
    "Souvenir Gothic",
    "Stymie",
    "Bernhard Modern",
    "Grand Ronde Script",
    "Ondine",
    "PT Barnum",
    "Kaufmann",
    "Bolt",
    "Antique Olive Compact",
    "Garth Graphic",
    "Ronda",
    "Englische Schreibschrift",
    "Flash",
    "Gothic Outline",
    "Akzidenz-Grotesk",
    "TD Logos",
    "Shannon",
    "Oberon",
    "Callisto",
    "Charter",
    "Plantin",
    "Helvetica Black",
    "Helvetica Light",
    "Arnold Boecklin",
    "Fette Fraktur",
    "Greek",
];

/// Names of today, or of other programs, and the typestyle that looks the same.
const OTHERS: [(&str, u16); 20] = [
    ("Arial", 4),
    ("Arial Narrow", 91),
    ("Avant Garde Gothic", 52),
    ("Book Antiqua", 74),
    ("Bookman Old Style", 151),
    ("Century Gothic", 52),
    ("CG Times", 5),
    ("CG Triumvirate", 4),
    ("Courier New", COURIER),
    ("Geneva", 4),
    ("Helv", 4),
    ("ITC Zapf Dingbats", 82),
    ("Liberation Mono", COURIER),
    ("Liberation Sans", 4),
    ("Liberation Serif", 5),
    ("Monaco", COURIER),
    ("New York", 5),
    ("Times New Roman", 5),
    ("Tms Rmn", 5),
    ("Univers 55", 46),
];

/// The typestyle of a document that names none, and the one for fonts that WordStar does not know.
pub(crate) const COURIER: u16 = 3;
pub(crate) const TIMES: u16 = 5;

/// The font of a text that names none: ten letters to an inch.
pub(crate) const FIRST: Font = Font { width: 180, height: 240, typestyle: COURIER };
/// So many letters before a decimal point are looked at.
pub(crate) const MOST_WHOLE: usize = 100;

/// Those whose letters are all as wide, of the typestyles that are used most.
const FIXED: [u16; 12] = [0, 1, 2, COURIER, 6, 8, 10, 48, 121, 130, 138, 157];
/// Those without serifs.
const SANS: [u16; 12] = [4, 12, 45, 46, 49, 61, 73, 88, 91, 115, 145, 241];

/// The bits of the word that a font is in.
const NUMBER: u16 = 0x1ff;
const PROPORTIONAL: u16 = 1 << 15;
const LETTER_QUALITY: u16 = 1 << 14;
const SERIF: u16 = 1 << 10;
/// Which set of characters the font has: 0 the PC's own, 1 the later one for the West, 2 mathematics, 3 signs.
const SET: u16 = 3 << 12;
const LATIN: u16 = 1 << 12;
pub(crate) const SIGNS: u16 = SET;

/// The name of the font in this word.
pub(crate) fn name(word: u16) -> Option<&'static str> {
    NAMES.get(usize::from(word & NUMBER)).copied()
}

/// Whether the letters of the font in this word are from the later set.
pub(crate) fn is_latin(word: u16) -> bool {
    word & SET == LATIN
}

/// Whether the font in this word has no letters but signs.
pub(crate) fn has_signs(word: u16) -> bool {
    word & SET > LATIN
}

/// The number of the font with this name, and whether it is that one and not only like it.
pub(crate) fn number(name: &str) -> Option<(u16, bool)> {
    if let Some(at) = NAMES.iter().position(|own| own.eq_ignore_ascii_case(name)) {
        return Some((at as u16, true));
    }
    OTHERS.iter().find(|other| other.0.eq_ignore_ascii_case(name)).map(|other| (other.1, false))
}

/// The word for the font with this number.
pub(crate) fn word(number: u16, is_latin: bool) -> u16 {
    let kind = if FIXED.contains(&number) { 0 } else { PROPORTIONAL };
    let look = if SANS.contains(&number) { 0 } else { SERIF };
    number | kind | look | LETTER_QUALITY | if is_latin { LATIN } else { 0 }
}

/// How wide a letter of a font is about, in 1/1800 inch, for its height in 1/1440 inch.
pub(crate) fn width(word: u16, height: u16) -> u16 {
    // In thousandths of the height: from the fonts of documents of the time.
    let part = match word & NUMBER {
        number if FIXED.contains(&number) => 600,
        number if SANS.contains(&number) => 530,
        _ => 460,
    };
    (u32::from(height) * part * 5 / 4 / 1000).clamp(1, 0xffff) as u16
}

/// How wide a letter of ASCII is about, in the same unit.
pub(crate) fn letter_width(word: u16, height: u16, letter: u8) -> i64 {
    let wide = i64::from(width(word, height));
    if FIXED.contains(&(word & NUMBER)) {
        return wide;
    }
    let part = match letter {
        b' ' | b'.' | b',' | b':' | b';' | b'!' | b'\'' | b'i' | b'j' | b'l' | b't' | b'f' | b'I' => 60,
        b'm' | b'w' | b'M' | b'W' | b'@' => 165,
        b'A'..=b'Z' => 140,
        // A place where a word may be parted.
        0x1e => 0,
        _ => 108,
    };
    wide * part / 100
}

/// Whether a letter of a number is before its decimal point.
pub(crate) fn is_whole(letter: u8) -> bool {
    matches!(letter, b'0'..=b'9' | b',' | b'$' | b'-' | b'(')
}

const COLORS: [[u8; 3]; 16] = [
    [0, 0, 0],
    [0, 0, 170],
    [0, 170, 0],
    [0, 170, 170],
    [170, 0, 0],
    [170, 0, 170],
    [170, 85, 0],
    [170, 170, 170],
    [85, 85, 85],
    [85, 85, 255],
    [85, 255, 85],
    [85, 255, 255],
    [255, 85, 85],
    [255, 85, 255],
    [255, 255, 85],
    [255, 255, 255],
];

/// The number of white letters on black.
pub(crate) const WHITE_ON_BLACK: u8 = 15;

/// The colour with this number.
pub(crate) fn color(number: u8) -> Option<Rgb> {
    COLORS.get(usize::from(number)).copied().map(Rgb::from_bytes)
}

/// The number of the nearest colour that can be seen on paper.
pub(crate) fn nearest_color(color: Rgb) -> u8 {
    let parts = color.to_bytes();
    let far = |other: &[u8; 3]| -> i32 {
        other.iter().zip(parts).map(|(&a, b)| (i32::from(a) - i32::from(b)).pow(2)).sum()
    };
    let all = COLORS[..usize::from(WHITE_ON_BLACK)].iter().enumerate();
    all.min_by_key(|(_, other)| far(other)).map_or(0, |(number, _)| number as u8)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fonts_have_one_number_each() {
        for number in 0..245 {
            let name = name(word(number, false)).unwrap();
            assert_eq!(super::number(name), Some((number, true)), "{name}");
        }
        assert_eq!((name(245), number("times new roman"), number("x")), (None, Some((5, false)), None));
        assert!(OTHERS.iter().all(|other| !NAMES.contains(&other.0) && other.1 < 245));
    }

    #[test]
    fn words_of_fonts() {
        // As documents of the time have them, but for the bits that only a printer driver knows.
        assert_eq!([word(COURIER, false), word(5, false), word(4, false)], [0x4403, 0xc405, 0xc004]);
        assert!(is_latin(word(5, true)) && !is_latin(word(5, false)) && has_signs(0x2005));
        assert_eq!((width(COURIER, 240), width(5, 240)), (180, 138));
    }

    #[test]
    fn colours() {
        for number in 0..15 {
            assert_eq!(nearest_color(color(number).unwrap()), number);
        }
        assert_eq!((nearest_color(Rgb::from_bytes([250, 90, 80])), color(16)), (12, None));
    }
}
