//! What the reader and the writer both know by number: Word's own styles, kinds of numbers, colours and lines.

use docmeleon_core::{Color, Rgb};
use docmeleon_text::{BorderKind, NoteKind, NoteNumbers, NumberKind, TabKind, TabLeader, Underline};

/// Fonts that have signs in the place of letters, also where a file does not say so.
pub(crate) const SIGN_FONTS: [&str; 6] =
    ["Symbol", "Wingdings", "Wingdings 2", "Wingdings 3", "Webdings", "Zapf Dingbats"];

/// The name of the style of a paragraph that has none, or its second name. Word knows no paragraph without a style.
pub(crate) const NO_STYLE: &str = "NoStyle";

/// Word's own styles, by their numbers and the names that Word shows ([MS-DOC] 2.9.271).
const STYLES: &[(u16, &str)] = &[
    (0, "Normal"),
    (29, "Footnote Text"),
    (30, "Comment Text"),
    (31, "Header"),
    (32, "Footer"),
    (33, "Index Heading"),
    (34, "Caption"),
    (35, "Table of Figures"),
    (36, "Envelope Address"),
    (37, "Envelope Return"),
    (38, "Footnote Reference"),
    (39, "Comment Reference"),
    (40, "Line Number"),
    (41, "Page Number"),
    (42, "Endnote Reference"),
    (43, "Endnote Text"),
    (62, "Title"),
    (66, "Body Text"),
    (67, "Body Text Indent"),
    (74, "Subtitle"),
    (85, "Hyperlink"),
    (86, "FollowedHyperlink"),
    (87, "Strong"),
    (88, "Emphasis"),
    (89, "Document Map"),
    (90, "Plain Text"),
];

/// Names that have a number behind them, with the number of the first.
const STYLES_WITH_NUMBER: &[(u16, &str)] = &[(1, "Heading "), (10, "Index "), (19, "TOC ")];

/// The number that Word has for a style with this name; none if it is no one of its own.
pub(crate) fn known_style(name: &str) -> Option<u16> {
    let own = STYLES.iter().find(|(_, own)| *own == name).map(|(number, _)| *number);
    own.or_else(|| {
        STYLES_WITH_NUMBER.iter().find_map(|(first, own)| match name.strip_prefix(own)?.as_bytes() {
            [n @ b'1'..=b'9'] => Some(first + u16::from(n - b'1')),
            _ => None,
        })
    })
}

/// The name of a style of Word's own; none for others. Files have it in the language that the program spoke.
pub(crate) fn name_of(number: u16) -> Option<String> {
    let own = STYLES.iter().find(|(own, _)| *own == number).map(|(_, name)| (*name).to_owned());
    own.or_else(|| {
        let with_number = |(first, name): &(u16, &str)| {
            let n = number.checked_sub(*first).filter(|n| *n < 9)?;
            Some(format!("{name}{}", n + 1))
        };
        STYLES_WITH_NUMBER.iter().find_map(with_number)
    })
}

/// The name that a program shows for a style. Files have some of Word's own names in small letters.
pub(crate) fn shown_name(name: &str) -> String {
    // Other names for the same style come behind a comma.
    let name = name.split(',').next().unwrap_or_default();
    let name: String = name.chars().filter(|c| !c.is_control()).collect();
    let name = name.trim();
    if let Some((_, shown)) = STYLES.iter().find(|(_, shown)| shown.eq_ignore_ascii_case(name)) {
        return (*shown).to_owned();
    }
    for (_, shown) in STYLES_WITH_NUMBER {
        let (own, number) = name.split_at_checked(shown.len()).unwrap_or((name, ""));
        if own.eq_ignore_ascii_case(shown) && matches!(number.as_bytes(), [b'1'..=b'9']) {
            return format!("{shown}{number}");
        }
    }
    name.to_owned()
}

/// The name that Word has in a file for a style.
pub(crate) fn file_name(name: &str) -> String {
    let is_small = ["Heading ", "TOC ", "Index "]
        .iter()
        .any(|own| name.strip_prefix(own).is_some_and(|number| matches!(number.as_bytes(), [b'1'..=b'9'])))
        || matches!(
            name,
            "Header"
                | "Footer"
                | "Caption"
                | "Page Number"
                | "Line Number"
                | "Footnote Text"
                | "Footnote Reference"
                | "Endnote Text"
                | "Endnote Reference"
                | "Table of Figures"
        );
    match is_small {
        true if name.starts_with("TOC") || name == "Table of Figures" => {
            name.replace("TOC", "toc").replace("Table of Figures", "table of figures")
        }
        true => name.to_lowercase(),
        false => name.to_owned(),
    }
}

/// The colours that have a number, from 1 on.
const COLORS: [[u8; 3]; 16] = [
    [0, 0, 0],
    [0, 0, 255],
    [0, 255, 255],
    [0, 255, 0],
    [255, 0, 255],
    [255, 0, 0],
    [255, 255, 0],
    [255, 255, 255],
    [0, 0, 128],
    [0, 128, 128],
    [0, 128, 0],
    [128, 0, 128],
    [128, 0, 0],
    [128, 128, 0],
    [128, 128, 128],
    [192, 192, 192],
];

/// The colour with a number; 0 is what the program takes.
pub(crate) fn color_of(number: u8) -> Color {
    let known = usize::from(number).checked_sub(1).and_then(|at| COLORS.get(at));
    known.map_or(Color::Auto, |&bytes| Color::Rgb(Rgb::from_bytes(bytes)))
}

/// The number of the colour that is nearest to one.
pub(crate) fn number_of(color: Color) -> u8 {
    let Color::Rgb(rgb) = color else { return 0 };
    let own = rgb.to_bytes();
    let far = |bytes: &[u8; 3]| -> u32 {
        bytes.iter().zip(own).map(|(a, b)| u32::from(a.abs_diff(b)) * u32::from(a.abs_diff(b))).sum()
    };
    (0..COLORS.len()).min_by_key(|&at| far(&COLORS[at])).map_or(0, |at| at as u8 + 1)
}

/// What the numbers of notes look like where nothing is said.
pub(crate) fn usual_numbers(kind: NoteKind) -> NoteNumbers {
    let numbers = match kind {
        NoteKind::Footnote => NumberKind::Decimal,
        NoteKind::Endnote => NumberKind::LowerRoman,
    };
    NoteNumbers { kind: numbers, ..NoteNumbers::default() }
}

/// Kinds of numbers by Office's numbers for them ([MS-OSHARED] 2.2.1.3).
const NUMBERS: [(u16, NumberKind); 13] = [
    (0, NumberKind::Decimal),
    (1, NumberKind::UpperRoman),
    (2, NumberKind::LowerRoman),
    (3, NumberKind::UpperLetter),
    (4, NumberKind::LowerLetter),
    (5, NumberKind::Ordinal),
    (6, NumberKind::Words),
    (7, NumberKind::OrdinalWords),
    (9, NumberKind::Signs),
    (0x12, NumberKind::Circled),
    (0x16, NumberKind::TwoDigits),
    (0x39, NumberKind::Dashes),
    (0xff, NumberKind::None),
];

/// The kind that has a number; none if there is no such one in the model.
pub(crate) fn number_kind(number: u16) -> Option<NumberKind> {
    NUMBERS.iter().find(|(own, _)| *own == number).map(|(_, kind)| *kind)
}

/// The number of a kind; none for one that Word does not have.
pub(crate) fn number_of_kind(kind: NumberKind) -> Option<u16> {
    NUMBERS.iter().find(|(_, own)| *own == kind).map(|(number, _)| *number)
}

/// Lines below text by their numbers ([MS-DOC] 2.9.129); the first of a kind is the one that is written.
const UNDERLINES: [(u8, Underline); 18] = [
    (0, Underline::None),
    (1, Underline::Single),
    (2, Underline::Words),
    (3, Underline::Double),
    (4, Underline::Dotted),
    (6, Underline::Thick),
    (7, Underline::Dashed),
    (9, Underline::DashDot),
    (10, Underline::DashDotDot),
    (11, Underline::Wave),
    (20, Underline::Dotted),
    (23, Underline::Dashed),
    (25, Underline::DashDot),
    (26, Underline::DashDotDot),
    (27, Underline::Wave),
    (39, Underline::Dashed),
    (43, Underline::Double),
    (55, Underline::Dashed),
];

pub(crate) fn underline(number: u8) -> Underline {
    UNDERLINES.iter().find(|(own, _)| *own == number).map_or(Underline::Single, |(_, kind)| *kind)
}

/// The number of a line below text; none if there is no such one.
pub(crate) fn number_of_underline(kind: Underline) -> Option<u8> {
    UNDERLINES.iter().find(|(_, own)| *own == kind).map(|(number, _)| *number)
}

/// What a line around something looks like by its number ([MS-DOC] 2.9.17), and whether that is just what it is.
pub(crate) fn border_kind(number: u8) -> (BorderKind, bool) {
    match number {
        1 | 2 | 5 => (BorderKind::Single, true),
        3 => (BorderKind::Double, true),
        6 => (BorderKind::Dotted, true),
        7 | 0x16 => (BorderKind::Dashed, true),
        8 | 9 | 0x17 => (BorderKind::Dashed, false),
        // Waves, and lines that look raised or sunk.
        0x14 | 0x18..=0x1b => (BorderKind::Single, false),
        _ => (BorderKind::Double, false),
    }
}

/// The number of such a line, and whether that is just what it is.
pub(crate) fn number_of_border(kind: BorderKind) -> (u8, bool) {
    match kind {
        BorderKind::Single => (1, true),
        BorderKind::Double => (3, true),
        BorderKind::Dotted => (6, true),
        BorderKind::Dashed => (7, true),
        _ => (1, false),
    }
}

const TAB_KINDS: [TabKind; 5] =
    [TabKind::Left, TabKind::Center, TabKind::Right, TabKind::Decimal, TabKind::Bar];
const TAB_LEADERS: [TabLeader; 6] = [
    TabLeader::None,
    TabLeader::Dots,
    TabLeader::Hyphens,
    TabLeader::Line,
    TabLeader::ThickLine,
    TabLeader::MiddleDots,
];

/// What a tab stop is, by a byte ([MS-DOC] 2.9.299).
pub(crate) fn tab_of(byte: u8) -> (TabKind, TabLeader) {
    let kind = TAB_KINDS.get(usize::from(byte & 7)).copied().unwrap_or_default();
    (kind, TAB_LEADERS.get(usize::from(byte >> 3 & 7)).copied().unwrap_or_default())
}

/// The byte of a tab stop, and whether that says all of it.
pub(crate) fn byte_of_tab(kind: TabKind, leader: TabLeader) -> (u8, bool) {
    let at = TAB_KINDS.iter().position(|own| *own == kind).unwrap_or(0) as u8;
    match TAB_LEADERS.iter().position(|own| *own == leader) {
        Some(of) => (at | (of as u8) << 3, true),
        // Most like a line of "=" is one of "-".
        None => (at | 2 << 3, false),
    }
}

/// How much of the first colour is on the second one in a pattern with a number ([MS-DOC] 2.9.121), in thousandths.
pub(crate) fn pattern(number: u16) -> u32 {
    match number {
        1 => 1000,
        n @ 2..=13 => [50, 100, 200, 250, 300, 400, 500, 600, 700, 750, 800, 900][usize::from(n) - 2],
        // Stripes and checks, thick and thin.
        14..=19 => 500,
        20..=25 => 250,
        n @ 35..=62 => {
            const PARTS: [u32; 28] = [
                25, 75, 125, 150, 175, 225, 275, 325, 350, 375, 425, 450, 475, 525, 550, 575, 625, 650, 675,
                725, 775, 825, 850, 875, 925, 950, 975, 970,
            ];
            PARTS[usize::from(n) - 35]
        }
        _ => 0,
    }
}

/// Fields by the words that they start with, and the numbers that files have for them ([MS-DOC] 2.9.90).
const FIELDS: [(&str, u8); 34] = [
    ("REF", 3),
    ("SET", 6),
    ("IF", 7),
    ("INDEX", 8),
    ("STYLEREF", 10),
    ("SEQ", 12),
    ("TOC", 13),
    ("TITLE", 15),
    ("SUBJECT", 16),
    ("AUTHOR", 17),
    ("KEYWORDS", 18),
    ("COMMENTS", 19),
    ("CREATEDATE", 21),
    ("SAVEDATE", 22),
    ("PRINTDATE", 23),
    ("NUMPAGES", 26),
    ("NUMWORDS", 27),
    ("NUMCHARS", 28),
    ("FILENAME", 29),
    ("DATE", 31),
    ("TIME", 32),
    ("PAGE", 33),
    ("=", 34),
    ("QUOTE", 35),
    ("PAGEREF", 37),
    ("EQ", 49),
    ("MACROBUTTON", 51),
    ("MERGEFIELD", 59),
    ("DOCVARIABLE", 64),
    ("SECTION", 65),
    ("SECTIONPAGES", 66),
    ("NOTEREF", 72),
    ("DOCPROPERTY", 85),
    ("HYPERLINK", 88),
];

/// The number of the field that an instruction makes; none if it is not known.
pub(crate) fn number_of_field(instruction: &str) -> Option<u8> {
    let word = instruction.split_whitespace().next()?;
    FIELDS.iter().find(|(own, _)| own.eq_ignore_ascii_case(word)).map(|(_, number)| *number)
}

/// The word that a field with this number starts with; none if it is not known.
pub(crate) fn name_of_field(number: u8) -> Option<&'static str> {
    FIELDS.iter().find(|(_, own)| *own == number).map(|(name, _)| *name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_of_styles() {
        for (file, shown) in
            [("heading 1", "Heading 1"), ("toc 9", "TOC 9"), ("Normal", "Normal"), ("header", "Header")]
        {
            assert_eq!((shown_name(file).as_str(), file_name(shown).as_str()), (shown, file));
        }
        assert_eq!(shown_name("heading 10"), "heading 10");
        assert_eq!(shown_name("My style,ms"), "My style");
        assert_eq!(
            (known_style("Heading 3"), known_style("TOC 1"), known_style("Own")),
            (Some(3), Some(19), None)
        );
    }

    #[test]
    fn colors_by_number() {
        for number in 0..=16 {
            assert_eq!(number_of(color_of(number)), number);
        }
    }
}
