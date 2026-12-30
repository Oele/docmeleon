//! Styles, which lie on each other in stacks: what each of them says of the text.

use std::sync::Arc;

use docmeleon_core::{Length, Unit};
use docmeleon_packing::windows_font;
use docmeleon_text::{
    Alignment, Border, BorderKind, Borders, CharProps, LineSpacing, ParaProps, Sides, TabKind, TabLeader,
    TabStop, Underline,
};

use crate::file::{long, signed, word};

/// How many lengths of a file are an inch: it counts the points of printers in hundredths.
const INCH: Unit = Unit::per_inch(7227);
/// The font sizes are said in the points of today.
const SIZE: Unit = Unit::per_inch(7200);
/// A page is not wider or higher than this, which is some five feet.
const FARTHEST: i32 = 450_000;
/// Where in a style there is a bit for each thing that it says, and where there are some more.
const SAYS: usize = 302;
const SAYS_MORE: usize = 226;
/// Bits of the look of letters.
const BOLD: u16 = 1;
const ITALIC: u16 = 2;
const UNDERLINE: u16 = 4;
/// A word that the program fills in, such as the number of the page.
const FILLED_IN: u16 = 0x20;
const MOST_TABS: usize = 20;
/// Kinds of lines around a paragraph; others are plain ones.
const DOUBLE: u8 = 1;
const SHADOW: u8 = 2;
const DASHED: u8 = 3;

/// What is at one side of a paragraph: a line, the room between it and the text, and the room outside.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Side {
    pub kind: Option<u8>,
    pub width: Option<Length>,
    pub room: Option<Length>,
    pub outside: Option<Length>,
}

/// What a style says, or a stack of them: where one says nothing, the one below it holds.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Style {
    pub name: String,
    pub font: Option<Arc<str>>,
    pub has_signs: Option<bool>,
    pub size: Option<Length>,
    pub height: Option<Length>,
    pub bold: Option<bool>,
    pub italic: Option<bool>,
    pub underline: Option<bool>,
    pub is_filled_in: Option<bool>,
    /// Whether it says something of letters that is not known.
    pub has_more: bool,
    pub alignment: Option<Alignment>,
    /// The edges of the text, and how much farther in the first line and the others are.
    pub left: Option<Length>,
    pub right: Option<Length>,
    pub first_left: Option<Length>,
    pub next_left: Option<Length>,
    pub next_right: Option<Length>,
    pub above: Option<Length>,
    pub below: Option<Length>,
    pub tabs: Option<Vec<TabStop>>,
    /// What is around a paragraph: left, right, above and below.
    pub sides: [Side; 4],
    /// How many columns the text has, and the room between them.
    pub columns: Option<(u16, Length)>,
}

/// A length of a file, if it can be one.
pub(crate) fn length(n: i32) -> Option<Length> {
    (-FARTHEST..=FARTHEST).contains(&n).then(|| Length::new(n.into(), INCH))
}

/// The letters up to the end that is marked with a nought.
pub(crate) fn until_nought(data: &[u8]) -> &[u8] {
    &data[..data.iter().position(|&byte| byte == 0).unwrap_or(data.len())]
}

impl Style {
    /// Reads the record of a style.
    pub(crate) fn parse(data: &[u8]) -> Style {
        let bits = u64::from(long(data, SAYS)) | u64::from(long(data, SAYS + 4)) << 32;
        let says = |bit: u32| bits >> bit & 1 != 0;
        let at = |bit: u32, place: usize| says(bit).then(|| length(signed(data, place))).flatten();
        let look = word(data, 74);
        let on = |bit: u32, flag: u16| says(bit).then_some(look & flag != 0);
        let font = data.get(30..62).filter(|_| says(0)).map(until_nought).filter(|name| !name.is_empty());
        let font = font.map(|name| windows_font::name(name).0);
        let size = |bit: u32, place: usize| {
            let size = signed(data, place);
            (says(bit) && (100..=100_000).contains(&size)).then(|| Length::new(size.into(), SIZE))
        };
        Style {
            name: docmeleon_packing::charset::decode(850, until_nought(data.get(..30).unwrap_or(data)))
                .into_owned(),
            has_signs: font.as_deref().map(windows_font::has_signs),
            font: font.map(Into::into),
            size: size(1, 62),
            height: size(3, 70),
            bold: on(4, BOLD),
            italic: on(5, ITALIC),
            underline: on(6, UNDERLINE),
            is_filled_in: on(9, FILLED_IN),
            has_more: look & !(BOLD | ITALIC | UNDERLINE | FILLED_IN) != 0 && bits.count_ones() < 40,
            alignment: says(27).then(|| match word(data, 236) {
                1 => Alignment::Right,
                2 => Alignment::Center,
                3 => Alignment::Justify,
                _ => Alignment::Left,
            }),
            left: at(10, 76),
            right: at(11, 80),
            first_left: at(12, 84),
            next_left: at(14, 92),
            next_right: at(15, 96),
            above: at(16, 100),
            below: (word(data, SAYS_MORE) & 0x8000 != 0).then(|| length(signed(data, 392))).flatten(),
            tabs: says(17).then(|| tabs(data)),
            sides: std::array::from_fn(|side| Side::parse(data, side)),
            columns: says(34)
                .then(|| (word(data, 253).clamp(1, 20), length(signed(data, 255)).unwrap_or(Length::ZERO))),
        }
    }

    /// What this one says over what the one below it does.
    pub(crate) fn over(self, below: &Style) -> Style {
        Style {
            name: self.name,
            font: self.font.or_else(|| below.font.clone()),
            has_signs: self.has_signs.or(below.has_signs),
            size: self.size.or(below.size),
            height: self.height.or(below.height),
            bold: self.bold.or(below.bold),
            italic: self.italic.or(below.italic),
            underline: self.underline.or(below.underline),
            is_filled_in: self.is_filled_in.or(below.is_filled_in),
            has_more: self.has_more || below.has_more,
            alignment: self.alignment.or(below.alignment),
            left: self.left.or(below.left),
            right: self.right.or(below.right),
            first_left: self.first_left.or(below.first_left),
            next_left: self.next_left.or(below.next_left),
            next_right: self.next_right.or(below.next_right),
            above: self.above.or(below.above),
            below: self.below.or(below.below),
            tabs: self.tabs.or_else(|| below.tabs.clone()),
            sides: std::array::from_fn(|side| self.sides[side].over(below.sides[side])),
            columns: self.columns.or(below.columns),
        }
    }

    /// How letters look.
    pub(crate) fn chars(&self) -> CharProps {
        CharProps {
            font: self.font.clone(),
            size: self.size,
            bold: self.bold,
            italic: self.italic,
            underline: self.underline.map(|on| if on { Underline::Single } else { Underline::None }),
            ..CharProps::default()
        }
    }

    /// How a paragraph stands.
    pub(crate) fn paras(&self) -> ParaProps {
        let some = |length: Option<Length>| length.unwrap_or(Length::ZERO);
        let sum = |one: Option<Length>, other: Option<Length>| (some(one) + some(other), one.or(other));
        // The lines behind the first one are where a paragraph is.
        let (left, says_left) = sum(self.left, self.next_left);
        let (right, says_right) = sum(self.right, self.next_right);
        let first = some(self.first_left) - some(self.next_left);
        ParaProps {
            alignment: self.alignment,
            left: says_left.map(|_| left),
            right: says_right.map(|_| right),
            first_line: self.first_left.or(self.next_left).map(|_| first),
            above: self.above.map(|above| above.max(Length::ZERO)),
            below: self.below.map(|below| below.max(Length::ZERO)),
            line_spacing: self.height.map(LineSpacing::Exactly),
            borders: self.borders(),
            tabs: self.tabs.as_ref().map(|tabs| {
                // They count from the edge of the paragraph.
                let from = some(self.left);
                tabs.iter().map(|tab| TabStop { position: tab.position + from, ..*tab }).collect()
            }),
            ..ParaProps::default()
        }
    }
}

impl Side {
    /// Reads what the record of a style says of a side. For each number there is a bit in the word at 370, except for the room
    /// outside, of which only that of the left and the right side has one.
    fn parse(data: &[u8], side: usize) -> Side {
        let bits = word(data, 370);
        let at = |bit: usize, place: usize| {
            let says = bits >> (bit + side) & 1 != 0;
            says.then(|| length(signed(data, place + 4 * side))).flatten()
        };
        Side {
            kind: data.get(316 + side).copied().filter(|_| bits >> (2 + side) & 1 != 0),
            width: at(6, 320),
            room: at(10, 340),
            outside: length(signed(data, 372 + 4 * side)).filter(|&length| length > Length::ZERO),
        }
    }

    fn over(self, below: Side) -> Side {
        Side {
            kind: self.kind.or(below.kind),
            width: self.width.or(below.width),
            room: self.room.or(below.room),
            outside: self.outside.or(below.outside),
        }
    }

    fn has_line(&self) -> bool {
        self.width.is_some_and(|width| width > Length::ZERO)
    }

    /// The room that a paragraph has more on this side for it, if no one with the same lines is there.
    pub(crate) fn more_room(&self) -> Length {
        let room = if self.has_line() { Length::ZERO } else { self.room.unwrap_or(Length::ZERO) };
        room.max(Length::ZERO) + self.outside.unwrap_or(Length::ZERO)
    }
}

impl Style {
    /// Whether some line has a shadow.
    pub(crate) fn has_shadow(&self) -> bool {
        self.sides.iter().any(|side| side.has_line() && side.kind == Some(SHADOW))
    }

    fn borders(&self) -> Option<Borders> {
        if !self.sides.iter().any(Side::has_line) {
            return None;
        }
        let border = |side: Side| {
            let kind = match side.kind {
                Some(DOUBLE) => BorderKind::Double,
                Some(DASHED) => BorderKind::Dashed,
                _ => BorderKind::Single,
            };
            side.width.filter(|_| side.has_line()).map(|width| Border { kind, width, ..Border::default() })
        };
        let [left, right, top, bottom] = self.sides;
        let sides = Sides { top, right, bottom, left };
        let room = sides.map(|side| side.room.unwrap_or(Length::ZERO).max(Length::ZERO));
        Some(Borders { sides: sides.map(border), room, ..Borders::default() })
    }
}

/// The tab stops of a style: how many, their kinds, what is before each of them, and where they are.
fn tabs(data: &[u8]) -> Vec<TabStop> {
    let count = usize::from(word(data, 104)).min(MOST_TABS);
    let mut tabs = Vec::with_capacity(count);
    for at in 0..count {
        let place = data.get(146 + 4 * at..).map_or(0, |data| signed(data, 0));
        let Some(position) = length(place).filter(|&place| place > Length::ZERO) else { continue };
        let kind = match data.get(106 + at) {
            Some(1) => TabKind::Right,
            Some(2) => TabKind::Center,
            Some(3) => TabKind::Decimal,
            _ => TabKind::Left,
        };
        let leader = match data.get(126 + at) {
            Some(b'.') => TabLeader::Dots,
            Some(b'-') => TabLeader::Hyphens,
            Some(b'_') => TabLeader::Line,
            Some(b'=') => TabLeader::Equals,
            _ => TabLeader::None,
        };
        tabs.push(TabStop { position, kind, leader });
    }
    tabs.sort_by_key(|tab| tab.position);
    tabs.dedup_by_key(|tab| tab.position);
    tabs
}
