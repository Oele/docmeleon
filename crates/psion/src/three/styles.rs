//! Styles of paragraphs and of letters. The program calls the second emphases. Text names both by two letters.

use std::collections::HashMap;

use docmeleon_core::{Budget, Error, Length};
use docmeleon_packing::charset;
use docmeleon_text::{
    Alignment, CharProps, Font, FontFamily, LineSpacing, ParaProps, Position, Style, StyleId, StyleKind,
    TabKind, TabStop, Underline,
};

use super::LETTERS;

/// How long what a style says of paragraphs is, with what comes before it.
const WHOLE: usize = 80;
/// The number of the font of another style.
const INHERITED: u16 = 0xffff;
/// Bits of the byte that says what is underlined and so on.
const UNDERLINE: u8 = 1;
const BOLD: u8 = 2;
const ITALIC: u8 = 4;
const SUPER: u8 = 8;
const SUB: u8 = 16;
/// The bit of a style that text has where nobody chose one.
const USUAL: u8 = 4;

/// The styles of a file.
#[derive(Clone, Debug, Default)]
pub(super) struct Styles {
    /// As the document has them.
    pub(super) made: Vec<Style>,
    paragraphs: HashMap<[u8; 2], StyleId>,
    /// None for an emphasis that is no emphasis.
    emphases: HashMap<[u8; 2], Option<StyleId>>,
    /// The style that text has where nobody chose one, and that others take what they do not say from.
    pub(super) usual: Option<StyleId>,
}

impl Styles {
    /// Takes a record.
    pub(super) fn add(&mut self, record: &[u8], is_emphasis: bool, budget: &mut Budget) -> Result<(), Error> {
        budget.memory(size_of::<Style>() + 200 + 8 * size_of::<TabStop>())?;
        // What a damaged one does not have is nothing.
        let mut whole = [0; WHOLE];
        let len = record.len().min(WHOLE);
        whole[..len].copy_from_slice(&record[..len]);
        let name = whole[2..18].split(|&byte| byte == 0).next().unwrap_or_default();
        let id = StyleId(self.made.len() as u32);
        let mut style = Style {
            name: charset::decode(LETTERS, name).into_owned(),
            chars: chars(&whole),
            ..Style::default()
        };
        let code = [whole[0], whole[1]];
        if is_emphasis {
            style.kind = StyleKind::Character;
            let says_nothing = whole[18] & USUAL != 0 && style.chars.is_empty();
            self.emphases.entry(code).or_insert((!says_nothing).then_some(id));
            if says_nothing {
                return Ok(());
            }
        } else {
            style.paras = paras(&whole);
            self.paragraphs.entry(code).or_insert(id);
            if whole[18] & USUAL != 0 {
                self.usual.get_or_insert(id);
            }
        }
        self.made.push(style);
        Ok(())
    }

    /// When all records are there: what styles of paragraphs do not say of letters is as in the usual one.
    pub(super) fn settle(&mut self) {
        let Some(usual) = self.usual.map(|usual| self.made[usual.0 as usize].chars.clone()) else { return };
        for style in self.made.iter_mut().filter(|style| style.kind == StyleKind::Paragraph) {
            style.chars = style.chars.over(&usual);
        }
    }

    pub(super) fn paragraph(&self, code: [u8; 2]) -> Option<StyleId> {
        self.paragraphs.get(&code).copied()
    }

    /// The emphasis with these letters, if it is one.
    pub(super) fn emphasis(&self, code: [u8; 2]) -> Option<StyleId> {
        self.emphases.get(&code).copied().flatten()
    }

    /// What is known of the fonts beside their names.
    pub(super) fn known_fonts(&self) -> Vec<Font> {
        let mut fonts: Vec<Font> = Vec::new();
        for name in self.made.iter().filter_map(|style| style.chars.font.as_ref()) {
            if TYPED.contains(&&**name) && !fonts.iter().any(|font| font.name == *name) {
                let family = FontFamily::Modern;
                fonts.push(Font { name: name.clone(), family, is_fixed: Some(true), other: None });
            }
        }
        fonts.retain(Font::says_more);
        fonts
    }
}

fn word(record: &[u8], at: usize) -> u16 {
    u16::from_le_bytes([record[at], record[at + 1]])
}

/// The fonts by their numbers.
fn font(number: u16) -> Option<&'static str> {
    Some(match number {
        0 => "Courier",
        1 => "Pica",
        2 => "Elite",
        3 => "Prestige",
        4 => "Letter Gothic",
        5 => "Gothic",
        6 => "Cubic",
        7 => "Lineprinter",
        8 => "Helvetica",
        9 => "Avant Garde",
        10 => "Spartan",
        11 => "Metro",
        12 => "Presentation",
        13 => "APL",
        14 => "OCR A",
        15 => "OCR B",
        16 => "Standard Roman",
        17 => "Emperor",
        18 => "Madeleine",
        19 => "Zapf Humanist",
        20 => "Classic",
        24 => "Times Roman",
        25 => "Century",
        26 => "Palatino",
        27 => "Souvenir",
        28 => "Garamond",
        29 => "Caledonia",
        30 => "Bodoni",
        31 => "University",
        32 => "Script",
        33 => "Script PS",
        36 => "Commercial Script",
        37 => "Park Avenue",
        38 => "Coronet",
        40 => "Greek",
        41 => "Kana",
        42 => "Hebrew",
        44 => "Russian",
        48 => "Narrator",
        49 => "Emphasis",
        50 => "Zapf Chancery",
        52 => "Old English",
        55 => "Cooper Black",
        56 => "Symbol",
        57 => "Line Draw",
        58 => "Math 7",
        59 => "Math 8",
        60 => "Dingbats",
        61 => "EAN",
        62 => "PC Line",
        _ => return None,
    })
}

/// Fonts of typewriters whose names do not tell it.
const TYPED: [&str; 5] = ["Pica", "Elite", "Prestige", "OCR A", "OCR B"];

/// What a style or an emphasis says of letters, from its twentieth byte on.
fn chars(record: &[u8]) -> CharProps {
    let (looks, inherited) = (record[22], record[26]);
    let bit = |bit: u8| (inherited & bit == 0).then_some(looks & bit != 0);
    let size = word(record, 24);
    CharProps {
        font: Some(word(record, 20)).filter(|&number| number != INHERITED).and_then(font).map(Into::into),
        size: (size > 0).then(|| Length::twips(size.into())),
        bold: bit(BOLD),
        italic: bit(ITALIC),
        underline: bit(UNDERLINE).map(|has| if has { Underline::Single } else { Underline::None }),
        position: match (bit(SUPER), bit(SUB)) {
            (Some(true), _) => Some(Position::Super),
            (_, Some(true)) => Some(Position::Sub),
            (Some(false), Some(false)) => Some(Position::Normal),
            _ => None,
        },
        ..CharProps::default()
    }
}

/// How the letters of a header look: eight bytes, of which the font, the look and the size are as in a style.
pub(super) fn band_chars(looks: &[u8]) -> CharProps {
    let mut record = [0; 28];
    record[20..26].copy_from_slice(&looks[..6]);
    chars(&record)
}

pub(super) fn alignment(number: u16) -> Option<Alignment> {
    [Alignment::Left, Alignment::Right, Alignment::Center, Alignment::Justify]
        .get(usize::from(number))
        .copied()
}

/// What a style says of paragraphs.
fn paras(record: &[u8; WHOLE]) -> ParaProps {
    // Those of the first line and of the left edge may be negative.
    let length = |at: usize| Length::twips((word(record, at) as i16).into());
    let [left, right, first, line, above, below] = [28, 30, 32, 36, 38, 40].map(length);
    let together = record[42];
    let tabs =
        record[48..].as_chunks::<4>().0.iter().take(word(record, 46).min(8).into()).map(|stop| TabStop {
            position: Length::twips(word(stop, 0).into()),
            kind: match word(stop, 2) {
                1 => TabKind::Right,
                2 => TabKind::Center,
                _ => TabKind::Left,
            },
            ..TabStop::default()
        });
    let mut tabs: Vec<TabStop> = tabs.collect();
    tabs.sort_by_key(|stop| stop.position);
    ParaProps {
        alignment: alignment(word(record, 34)),
        left: Some(left),
        right: Some(right),
        // The file has it from the edge of the text, as it has the left edge.
        first_line: Some(first - left),
        // The next program of the same maker reads it as the least that a line has.
        line_spacing: (line > Length::ZERO).then_some(LineSpacing::AtLeast(line)),
        above: Some(above.max(Length::ZERO)),
        below: Some(below.max(Length::ZERO)),
        keep_with_next: Some(together & 1 != 0),
        keep_together: Some(together & 2 != 0),
        page_break_before: Some(together & 4 != 0),
        // The ninth level is that of text.
        outline_level: Some(word(record, 44))
            .filter(|level| (1..=8).contains(level))
            .map(|level| level as u8),
        tabs: (!tabs.is_empty()).then_some(tabs),
        ..ParaProps::default()
    }
}
