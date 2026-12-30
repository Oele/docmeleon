//! How letters and paragraphs look in version 3.

use std::collections::HashMap;
use std::sync::Arc;

use docmeleon_core::{Color, Error, How, Length, Rgb, Unit, What};
use docmeleon_text::{
    Alignment, BorderKind, Borders, CharProps, Columns, LineSpacing, ParaProps, Position, TabKind, TabLeader,
    TabStop, Underline,
};

use crate::bytes::{byte, short, word};
use crate::kit::Kit;
use crate::looks::{CLASSES, LookId, around, indents, shade};
use crate::signs;

/// Lengths are in 1/1800 inch.
const UNIT: Unit = Unit::per_inch(1800);
/// How far tab stops are apart if a paragraph has none of its own.
pub(super) const TAB: u16 = 1000;
/// How many tab stops a paragraph has room for.
const TABS: usize = 40;
/// The colours, by number.
const COLORS: [[u8; 3]; 8] = [
    [0, 0, 0],
    [0, 0, 255],
    [0, 255, 0],
    [0, 255, 255],
    [255, 0, 0],
    [255, 0, 255],
    [255, 255, 0],
    [255, 255, 255],
];

pub(super) fn units(n: u16) -> Length {
    Length::new(n.into(), UNIT)
}

/// A colour that is not black: black is what letters have by themselves.
pub(super) fn color(number: u8) -> Rgb {
    COLORS.get(usize::from(number)).copied().map_or(Rgb::BLACK, Rgb::from_bytes)
}

/// So many percents of a colour behind something; none if there is nothing.
pub(super) fn ground(percents: u8, number: u8) -> Color {
    if percents == 0 { Color::Auto } else { Color::Rgb(shade(percents, color(number))) }
}

/// The looks of letters, with the names of the fonts.
#[derive(Default)]
pub(super) struct Letters<'a> {
    fonts: Vec<Vec<Arc<str>>>,
    known: HashMap<&'a [u8], [LookId; CLASSES]>,
}

impl<'a> Letters<'a> {
    pub(super) fn new(fonts: &[Vec<&[u8]>], kit: &mut Kit) -> Result<Letters<'a>, Error> {
        let mut names = Vec::new();
        for of_class in fonts {
            kit.budget.memory(of_class.len().saturating_mul(120))?;
            names.push(of_class.iter().map(|name| signs::text(name).trim().into()).collect());
        }
        Ok(Letters { fonts: names, known: HashMap::new() })
    }

    /// The look for each kind of letters.
    pub(super) fn looks(&mut self, chars: &'a [u8], kit: &mut Kit) -> Result<[LookId; CLASSES], Error> {
        if let Some(&ids) = self.known.get(chars) {
            return Ok(ids);
        }
        kit.budget.memory(128)?;
        let mut ids = [0; CLASSES];
        for (class, id) in ids.iter_mut().enumerate() {
            let look = self.look(chars, class);
            *id = kit.looks.id(look, &mut kit.budget)?;
        }
        // Wider and narrower letters.
        kit.lose_unless(
            chars.iter().skip(9).take(CLASSES).all(|&percents| matches!(percents, 0 | 100)),
            What::CharacterFormat,
            How::Dropped,
        );
        self.known.insert(chars, ids);
        Ok(ids)
    }

    fn look(&self, chars: &[u8], class: usize) -> CharProps {
        let size = units(word(chars, 0));
        let font = self.fonts.get(class).and_then(|fonts| fonts.get(usize::from(byte(chars, 2 + class))));
        let room = byte(chars, 16 + class).cast_signed();
        let flags = byte(chars, 26);
        let has = |bit: u8| (flags & 1 << bit != 0).then_some(true);
        CharProps {
            font: font.filter(|font| !font.is_empty()).cloned(),
            size: Some(size).filter(|size| *size > Length::ZERO),
            italic: has(0),
            bold: has(1),
            underline: has(2).map(|_| Underline::Single),
            outline: has(3),
            shadow: has(4),
            position: match (has(5), has(6)) {
                (Some(_), _) => Some(Position::Super),
                (_, Some(_)) => Some(Position::Sub),
                _ => None,
            },
            color: Some(byte(chars, 24)).filter(|&n| n != 0).map(|n| Color::Rgb(color(n))),
            background: Some(ground(byte(chars, 25), byte(chars, 23)))
                .filter(|ground| *ground != Color::Auto),
            spacing: Some(room).filter(|&room| room != 0).map(|room| size.scaled(room.into(), 100)),
            ..CharProps::default()
        }
    }
}

/// How a paragraph stands, whose letters have this size.
pub(super) fn paras(paras: &[u8], size: Length) -> ParaProps {
    let left = units(word(paras, 0));
    let [edge, first_line] = indents(left, Length::new(short(paras, 4).into(), UNIT));
    let line = word(paras, 6);
    let has_border = byte(paras, 181) != 0;
    ParaProps {
        alignment: Some(match byte(paras, 11) {
            1 => Alignment::Left,
            2 => Alignment::Right,
            3 => Alignment::Center,
            _ => Alignment::Justify,
        }),
        left: Some(edge),
        right: Some(units(word(paras, 2))),
        first_line: Some(first_line),
        above: Some(units(word(paras, 183))),
        below: Some(units(word(paras, 8))),
        line_spacing: match line {
            0 => None,
            // So many percents of the size of the letters, or a height.
            1..=0x7fff => Some(LineSpacing::AtLeast(size.scaled(line.into(), 100))),
            _ => Some(LineSpacing::Exactly(units(line & 0x7fff))),
        },
        tabs: Some(tabs(paras, left)),
        borders: has_border.then(|| Borders {
            sides: around(BorderKind::Single, Length::points(1).scaled(1, 2)),
            ..Borders::default()
        }),
        background: Some(ground(byte(paras, 180), 0)),
        ..ParaProps::default()
    }
}

/// The tab stops of a paragraph; none if they are as in every other one.
fn tabs(paras: &[u8], left: Length) -> Vec<TabStop> {
    let stops = (0..TABS).map(|at| 12 + 4 * at);
    // The last one is there twice at times.
    let is_usual = |(at, stop): (u16, usize)| {
        let position = word(paras, stop + 2);
        let is_plain = byte(paras, stop) == 0 && byte(paras, stop + 1) == 0;
        position == 0 || is_plain && (position == TAB * at || position == TAB * (at + 1))
    };
    if (0..).zip(stops.clone()).all(is_usual) {
        return Vec::new();
    }
    let stop = |at: usize| TabStop {
        position: left + units(word(paras, at + 2)),
        kind: match byte(paras, at) {
            1 => TabKind::Right,
            2 => TabKind::Center,
            3 => TabKind::Decimal,
            _ => TabKind::Left,
        },
        leader: if byte(paras, at + 1) == 0 { TabLeader::None } else { TabLeader::Dots },
    };
    stops.filter(|&at| word(paras, at + 2) != 0).map(stop).collect()
}

/// The columns that a paragraph is in.
pub(super) fn columns(paras: &[u8]) -> Columns {
    let count = u16::from(byte(paras, 172).max(1));
    if count == 1 {
        return Columns::default();
    }
    Columns { count, gap: units(word(paras, 174)), line: byte(paras, 173) > 1, uneven: Vec::new() }
}
