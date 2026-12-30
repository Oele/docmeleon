//! What the text of version 5 refers to: fonts, looks of letters and paragraphs, borders and pictures.

use std::collections::HashMap;
use std::sync::Arc;

use docmeleon_core::{Color, Error, How, Length, Rgb, Unit, What};
use docmeleon_text::{
    Alignment, Border, BorderKind, Borders, CharProps, Font, LineSpacing, Lines, ParaProps, Position, Sides,
    Strike, StyleKind, TabKind, TabLeader, TabStop, Underline,
};

use super::{Records, tag, text};
use crate::bytes::{byte, int, long, short, word};
use crate::kit::Kit;
use crate::looks::{CLASSES, KOREAN, LookId, indents};

/// Lengths are in 1/7200 inch, a hundredth of a point.
const UNIT: Unit = Unit::per_inch(7200);
/// But those of paragraphs are twice as fine.
const FINE: Unit = Unit::per_inch(14_400);
/// No colour.
const NONE: u32 = u32::MAX;

pub(super) fn units(n: impl Into<i64>) -> Length {
    Length::new(n.into(), UNIT)
}

fn fine(n: i32) -> Length {
    Length::new(n.into(), FINE)
}

/// A colour: red, green and blue in this order.
pub(super) fn color(data: &[u8], at: usize) -> Option<Rgb> {
    let number = long(data, at);
    let [red, green, blue, _] = number.to_le_bytes();
    (number != NONE).then(|| Rgb::from_bytes([red, green, blue]))
}

/// A line around something: its kind, its width and its colour.
pub(super) fn border(kind: u8, width: Length, color: Option<Rgb>) -> Option<Border> {
    let kind = match kind {
        0 => return None,
        3 | 7 => BorderKind::Dotted,
        2 | 4..=6 => BorderKind::Dashed,
        8..=11 | 13 => BorderKind::Double,
        _ => BorderKind::Single,
    };
    let color = color.filter(|color| *color != Rgb::BLACK).map_or(Color::Auto, Color::Rgb);
    Some(Border { kind, width, color })
}

/// How thick the lines are that a number stands for, in hundredths of a millimetre.
const WIDTHS: [i64; 16] = [10, 12, 15, 20, 25, 30, 40, 50, 60, 70, 100, 150, 200, 300, 400, 500];

/// The lines around something, and what is behind it.
#[derive(Clone, Debug, Default)]
pub(super) struct Fill {
    pub(super) sides: Sides<Option<Border>>,
    pub(super) color: Color,
    /// More is there than that: lines from corner to corner, a pattern, several colours or a picture.
    pub(super) has_more: bool,
}

impl Fill {
    fn new(data: &[u8]) -> Fill {
        let side = |n: usize| {
            let at = 2 + 6 * n;
            let hundredths = WIDTHS[usize::from(byte(data, at + 1)).min(WIDTHS.len() - 1)];
            border(byte(data, at), Length::new(hundredths, Unit::per_inch(2540)), color(data, at + 2))
        };
        let sides = Sides { left: side(0), right: side(1), top: side(2), bottom: side(3) };
        let (color, has_more) = ground(data.get(32..).unwrap_or_default());
        // Which of the lines from corner to corner are there, and of what kind.
        let is_crossed = word(data, 0) & 0xfc != 0 && byte(data, 26) != 0;
        Fill { sides, color, has_more: has_more || is_crossed }
    }
}

/// What is behind something, and whether there is more than one plain colour.
pub(super) fn ground(data: &[u8]) -> (Color, bool) {
    match long(data, 0) {
        0 => (Color::Auto, false),
        kinds if kinds & 1 != 0 => {
            (color(data, 4).map_or(Color::Auto, Color::Rgb), int(data, 12) > 0 || kinds & !1 != 0)
        }
        kinds if kinds & 4 != 0 => {
            // Colours that go over into each other: one that is between them. If there are more than two, their places come first.
            let count = (long(data, 21) as usize).min(data.len() / 4);
            let first = 25 + if count > 2 { 4 * count } else { 0 };
            let colors: Vec<Rgb> = (0..count).filter_map(|n| color(data, first + 4 * n)).collect();
            let mean = |of: fn(&Rgb) -> u16| {
                (colors.iter().map(|color| u64::from(of(color))).sum::<u64>() / colors.len() as u64) as u16
            };
            let between = || {
                let [red, green, blue] = [mean(|color| color.red), mean(|c| c.green), mean(|c| c.blue)];
                Color::Rgb(Rgb { red, green, blue })
            };
            let is_one = colors.windows(2).all(|two| two[0] == two[1]);
            (if colors.is_empty() { Color::Auto } else { between() }, !is_one)
        }
        _ => (Color::Auto, true),
    }
}

/// What the document has for its text.
pub(super) struct Info<'a> {
    pub(super) files: Vec<&'a [u8]>,
    fonts: [Vec<Arc<str>>; CLASSES],
    pub(super) fills: Vec<Fill>,
    chars: Vec<&'a [u8]>,
    tabs: Vec<&'a [u8]>,
    pub(super) numbers: Vec<&'a [u8]>,
    pub(super) bullets: Vec<&'a [u8]>,
    paras: Vec<&'a [u8]>,
    styles: Vec<&'a [u8]>,
    /// The looks that were asked for, with a colour behind them that a mark in the text gives.
    known: HashMap<(u32, Option<Rgb>), [LookId; CLASSES]>,
}

impl<'a> Info<'a> {
    pub(super) fn new(records: &Records<'a>, kit: &mut Kit) -> Result<Info<'a>, Error> {
        let mut info = Info {
            files: Vec::new(),
            fonts: Default::default(),
            fills: Vec::new(),
            chars: Vec::new(),
            tabs: Vec::new(),
            numbers: Vec::new(),
            bullets: Vec::new(),
            paras: Vec::new(),
            styles: Vec::new(),
            known: HashMap::new(),
        };
        let mut counts = [0usize; CLASSES];
        let mut class = 0;
        for node in records.all() {
            let data = node.data();
            kit.budget.memory(2 * size_of::<Fill>())?;
            match node.kind() {
                tag::COUNTS => {
                    (0..CLASSES).for_each(|n| counts[n] = int(data, 4 + 4 * n).max(0) as usize);
                }
                tag::FILE => info.files.push(data),
                tag::FONT => {
                    while class + 1 < CLASSES && info.fonts[class].len() >= counts[class] {
                        class += 1;
                    }
                    info.fonts[class].push(font(data, kit)?);
                }
                tag::FILL => info.fills.push(Fill::new(data)),
                tag::CHARS => info.chars.push(data),
                tag::TABS => info.tabs.push(data),
                tag::NUMBERS => info.numbers.push(data),
                tag::BULLET => info.bullets.push(data),
                tag::PARAS => info.paras.push(data),
                tag::STYLE => info.styles.push(data),
                _ => {}
            }
        }
        info.make_styles(kit)?;
        Ok(info)
    }

    fn make_styles(&mut self, kit: &mut Kit) -> Result<(), Error> {
        for at in 0..self.styles.len() {
            let data = self.styles[at];
            let (name, end) = text(data, 0);
            let (_, end) = text(data, end);
            let kind = if byte(data, end) & 7 == 1 { StyleKind::Character } else { StyleKind::Paragraph };
            let chars = word(data, end + 6).into();
            let look = self.looks(chars, None, kit)?[KOREAN];
            let paras = self.paras(word(data, end + 4), self.size(chars));
            let next = u32::from(byte(data, end + 1));
            let next = Some(next).filter(|&next| next as usize != at && (next as usize) < self.styles.len());
            kit.style(name, kind, next, look, paras)?;
        }
        Ok(())
    }

    /// The size of the letters of a look.
    pub(super) fn size(&self, chars: u32) -> Length {
        units(self.chars.get(chars as usize).map_or(1000, |data| int(data, 42)))
    }

    /// The look of each kind of letters.
    pub(super) fn looks(
        &mut self,
        chars: u32,
        mark: Option<Rgb>,
        kit: &mut Kit,
    ) -> Result<[LookId; CLASSES], Error> {
        if let Some(&ids) = self.known.get(&(chars, mark)) {
            return Ok(ids);
        }
        kit.budget.memory(128)?;
        let mut ids = [0; CLASSES];
        let data = self.chars.get(chars as usize).copied();
        for (class, id) in ids.iter_mut().enumerate() {
            let mut look = data.map_or_else(CharProps::default, |data| self.look(data, class));
            if let Some(mark) = mark {
                look.background = Some(Color::Rgb(mark));
            }
            *id = kit.looks.id(look, &mut kit.budget)?;
        }
        if let Some(data) = data {
            let flags = long(data, 46);
            // Wider and narrower letters, a line above, letters that stand out or in, and marks of emphasis.
            let is_wide = data.iter().skip(14).take(CLASSES).any(|&percents| percents != 100);
            if is_wide || flags >> 2 & 3 == 3 || flags & 3 << 13 != 0 || flags >> 21 & 15 != 0 {
                kit.lose(What::CharacterFormat, How::Dropped);
            }
        }
        self.known.insert((chars, mark), ids);
        Ok(ids)
    }

    fn look(&self, data: &[u8], class: usize) -> CharProps {
        let percents = i64::from(byte(data, 28 + class));
        let size = units(int(data, 42)).scaled(if percents == 0 { 100 } else { percents }, 100);
        let flags = long(data, 46);
        let has = |bit: u32| (flags & 1 << bit != 0).then_some(true);
        let room = i64::from(byte(data, 21 + class).cast_signed());
        let raised = i64::from(byte(data, 35 + class).cast_signed());
        let behind = match color(data, 60) {
            Some(color) => Color::Rgb(color),
            None => self.fill(word(data, 68)).map_or(Color::Auto, |fill| fill.color),
        };
        CharProps {
            font: self.fonts[class].get(usize::from(word(data, 2 * class))).cloned(),
            size: Some(size).filter(|size| *size > Length::ZERO),
            italic: has(0),
            bold: has(1),
            underline: (flags >> 2 & 3 == 1).then_some(match flags >> 4 & 15 {
                1 | 5 => Underline::Dashed,
                2 | 6 => Underline::Dotted,
                3 => Underline::DashDot,
                4 => Underline::DashDotDot,
                7..=10 => Underline::Double,
                11 | 12 => Underline::Wave,
                _ => Underline::Single,
            }),
            outline: (flags >> 8 & 7 != 0).then_some(true),
            shadow: (flags >> 11 & 3 != 0).then_some(true),
            strike: (flags >> 18 & 7 != 0).then_some(Strike::Single),
            position: match (has(15), has(16), raised) {
                (Some(_), ..) => Some(Position::Super),
                (_, Some(_), _) => Some(Position::Sub),
                (.., 0) => None,
                // More than zero is lower.
                _ => Some(Position::Raised(size.scaled(-raised, 100))),
            },
            color: color(data, 52).filter(|color| *color != Rgb::BLACK).map(Color::Rgb),
            background: Some(behind).filter(|color| *color != Color::Auto),
            spacing: Some(room).filter(|&room| room != 0).map(|room| size.scaled(room, 100)),
            kerning: has(30).map(|_| Length::points(1)),
            ..CharProps::default()
        }
    }

    /// Lines and what is behind them, by number from 1 on.
    pub(super) fn fill(&self, number: u16) -> Option<&Fill> {
        self.fills.get(usize::from(number).checked_sub(1)?)
    }

    /// What a paragraph says of itself in bits, and the number of its list.
    pub(super) fn flags(&self, paras: u16) -> (u32, u16) {
        self.paras.get(usize::from(paras)).map_or((0, 0), |data| (long(data, 0), word(data, 30)))
    }

    /// How a paragraph stands, whose letters have this size.
    pub(super) fn paras(&self, number: u16, size: Length) -> ParaProps {
        let Some(&data) = self.paras.get(usize::from(number)) else { return ParaProps::default() };
        let flags = long(data, 0);
        let has = |bit: u32| (flags & 1 << bit != 0).then_some(true);
        let left = fine(int(data, 4));
        let [edge, first_line] = indents(left, fine(int(data, 12)));
        // Newer files have the room between lines a second time, with one way more to say it.
        let (way, room) = match data.len() {
            54.. => (long(data, 46) & 31, int(data, 50)),
            _ => (flags & 3, int(data, 24)),
        };
        let fill = self.fill(word(data, 32)).cloned().unwrap_or_default();
        let has_lines = fill.sides != Sides::default();
        let level = (flags >> 25 & 7) as u8;
        ParaProps {
            alignment: Some(match flags >> 2 & 7 {
                1 => Alignment::Left,
                2 => Alignment::Right,
                3 => Alignment::Center,
                _ => Alignment::Justify,
            }),
            left: Some(edge),
            right: Some(fine(int(data, 8))),
            first_line: Some(first_line),
            above: Some(fine(int(data, 16))),
            below: Some(fine(int(data, 20))),
            line_spacing: match (way, room) {
                (_, ..=0) => Some(LineSpacing::Multiple(Lines::ONE)),
                (0, percents) => Some(LineSpacing::AtLeast(size.scaled(percents.into(), 100))),
                (1, height) => Some(LineSpacing::Exactly(fine(height))),
                // Only the room between two lines.
                (2, room) => Some(LineSpacing::AtLeast(size + fine(room))),
                (_, height) => Some(LineSpacing::AtLeast(fine(height))),
            },
            tabs: Some(self.stops(word(data, 28), left)),
            widow_control: has(16),
            keep_with_next: has(17),
            keep_together: has(18),
            outline_level: (flags >> 23 & 3 == 1).then_some(level + 1),
            borders: has_lines.then(|| Borders {
                sides: fill.sides,
                room: Sides {
                    left: units(short(data, 34)),
                    right: units(short(data, 36)),
                    top: units(short(data, 38)),
                    bottom: units(short(data, 40)),
                },
                ..Borders::default()
            }),
            background: Some(fill.color),
            ..ParaProps::default()
        }
    }

    fn stops(&self, number: u16, left: Length) -> Vec<TabStop> {
        let Some(&data) = self.tabs.get(usize::from(number)) else { return Vec::new() };
        let count = usize::from(word(data, 4));
        let stops = data.get(8..).unwrap_or_default().as_chunks::<8>().0.iter().take(count);
        let stop = |stop: &[u8; 8]| TabStop {
            position: left + fine(int(stop, 0)),
            kind: match byte(stop, 4) {
                1 => TabKind::Right,
                2 => TabKind::Center,
                3 => TabKind::Decimal,
                _ => TabKind::Left,
            },
            leader: match byte(stop, 5) {
                0 => TabLeader::None,
                1 => TabLeader::Line,
                2 | 4..=6 => TabLeader::Hyphens,
                _ => TabLeader::Dots,
            },
        };
        stops.map(stop).collect()
    }

    /// How many bytes the tab stops of a paragraph take.
    pub(super) fn cost(&self, number: u16) -> usize {
        let tabs = self.paras.get(usize::from(number)).map_or(0, |data| word(data, 28));
        self.tabs.get(usize::from(tabs)).map_or(0, |data| 4 * data.len())
    }
}

/// A font: its name, and that of one that can take its place.
fn font(data: &[u8], kit: &mut Kit) -> Result<Arc<str>, Error> {
    let (name, end) = text(data, 1);
    kit.budget.memory(2 * name.len() + 2 * size_of::<Font>())?;
    let name: Arc<str> = name.trim().into();
    if byte(data, 0) & 0x80 != 0 {
        let (other, _) = text(data, end + 1);
        let is_known = kit.document.fonts.iter().any(|font| font.name == name);
        kit.budget.work(kit.document.fonts.len())?;
        if !is_known && !other.trim().is_empty() {
            let other = Some(other.trim().into());
            kit.document.fonts.push(Font { name: name.clone(), other, ..Font::default() });
        }
    }
    Ok(name)
}
