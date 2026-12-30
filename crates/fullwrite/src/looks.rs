//! How letters look and how paragraphs stand.

use std::sync::Arc;

use docmeleon_core::{Length, Unit, What};
use docmeleon_packing::mac_font;
use docmeleon_text::{
    Alignment, Capitals, CharProps, LineSpacing, Lines, ParaProps, Position, Strike, TabKind, TabLeader,
    TabStop, Underline,
};

use crate::items::Item;
use crate::lines::{Line, sign};

/// A bit for each sign that turns something.
const fn bit(sign: u8) -> u32 {
    1 << (sign & 0x1f)
}

const BOLD: u32 = bit(0x83);
const ITALIC: u32 = bit(0x84);
const UNDERLINE: u32 = bit(0x85);
const OUTLINE: u32 = bit(0x86);
const SHADOW: u32 = bit(0x87);
const SMALL_CAPITALS: u32 = bit(0x88);
const SUPERSCRIPT: u32 = bit(0x8a);
const SUBSCRIPT: u32 = bit(0x8b);
const STRIKE: u32 = bit(0x8c);
const UNDERLINED_WORDS: u32 = bit(0x8e);
const DOUBLE_UNDERLINE: u32 = bit(0x8f);
const CLOSER: u32 = bit(0x90);
const WIDER: u32 = bit(0x91);
const DOTTED_UNDERLINE: u32 = bit(0x92);
const LINE_ABOVE: u32 = bit(0x93);
const CAPITALS: u32 = bit(0x94);
/// Capitals shown as small letters.
pub(crate) const SMALL_LETTERS: u32 = bit(0x95);
/// Two signs for the edges of the lines: none of them for the middle.
const LEFT: u32 = bit(0x9b);
const RIGHT: u32 = bit(0x9c);
/// The program parts words by itself, and puts soft hyphens in them.
pub(crate) const HYPHENATION: u32 = bit(0x81);
/// Taken for the line in the margin beside what was changed: it is on in what was put in later.
const CHANGED: u32 = bit(0x97);
/// These do something that is not known.
const UNKNOWN: u32 = bit(0x82) | bit(0x89) | bit(0x8d);

/// What the bits at the start of a line say, by the signs that turn the same. Others were not seen.
const OF_LINE: [(u32, u32); 11] = [
    (1, BOLD),
    (1 << 1, ITALIC),
    (1 << 2, UNDERLINE),
    (1 << 3, OUTLINE),
    (1 << 4, SHADOW),
    (1 << 8, SMALL_CAPITALS),
    (1 << 24, LEFT),
    (1 << 25, RIGHT),
    (1 << 26, HYPHENATION),
    (1 << 27, bit(0x82)),
    (1 << 28, CHANGED),
];
/// Those that must be for the other signs, but which is for which is not known.
const OTHERS_OF_LINE: u32 = 0x7f_fee0;

/// Numbers with 16 bits behind the point.
const ONE: i32 = 0x1_0000;

/// How the text looks at a place.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct State {
    /// What is on, by the signs that turn it.
    on: u32,
    pub(crate) font: u16,
    pub(crate) size: u16,
    /// From line to line: so many lines, or if negative so many points.
    pub(crate) spacing: i32,
}

impl Default for State {
    fn default() -> State {
        State { on: LEFT, font: mac_font::GENEVA, size: 12, spacing: ONE }
    }
}

impl State {
    /// Takes what a line says at its start; false if something is on there of which is not known what it is.
    pub(crate) fn start(&mut self, line: &Line<'_>) -> bool {
        if let Some((font, size, spacing)) = line.look {
            (self.font, self.size, self.spacing) = (font, size, spacing);
        }
        let Some(bits) = line.state else { return true };
        let known = OF_LINE.iter().fold(0, |known, one| known | one.1);
        let others = self.on & !known;
        self.on = OF_LINE.iter().filter(|one| bits & one.0 != 0).fold(0, |on, one| on | one.1);
        if bits & OTHERS_OF_LINE == 0 {
            return true;
        }
        self.on |= others;
        others != 0
    }

    /// Takes a sign that changes looks; false if it is none.
    pub(crate) fn sign(&mut self, sign: u8, number: u32) -> bool {
        match sign {
            // What was selected.
            0x80 => {}
            0x81..=0x95 | 0x97 | 0x9b | 0x9c => self.on ^= bit(sign),
            0x9d => self.spacing = ONE,
            0x9e => self.spacing = ONE + ONE / 2,
            0x9f => self.spacing = 2 * ONE,
            sign::SPACING => self.spacing = number.cast_signed(),
            sign::FONT => self.font = number as u16,
            sign::SIZE => self.size = number as u16,
            _ => return false,
        }
        true
    }

    pub(crate) fn has(&self, bit: u32) -> bool {
        self.on & bit != 0
    }

    /// What was turned on since then that a document has no word for.
    pub(crate) fn lost_since(&self, before: &State) -> Option<What> {
        let on = self.on & !before.on;
        let lost = [(LINE_ABOVE, What::CharacterFormat), (CHANGED, What::Revision), (UNKNOWN, What::Unknown)];
        lost.into_iter().find(|lost| on & lost.0 != 0).map(|lost| lost.1)
    }

    /// How the letters look.
    pub(crate) fn chars(&self) -> CharProps {
        let of = |bit: u32| Some(self.has(bit));
        let first = |list: &[(u32, Underline)]| list.iter().find(|one| self.has(one.0)).map(|one| one.1);
        let underline = first(&[
            (DOUBLE_UNDERLINE, Underline::Double),
            (UNDERLINED_WORDS, Underline::Words),
            (DOTTED_UNDERLINE, Underline::Dotted),
            (UNDERLINE, Underline::Single),
        ]);
        let capitals = if self.has(SMALL_CAPITALS) {
            Capitals::Small
        } else if self.has(CAPITALS) {
            Capitals::All
        } else {
            Capitals::None
        };
        let position = match (self.has(SUPERSCRIPT), self.has(SUBSCRIPT)) {
            (true, _) => Position::Super,
            (_, true) => Position::Sub,
            _ => Position::Normal,
        };
        let points = i64::from(self.has(WIDER)) - i64::from(self.has(CLOSER));
        CharProps {
            font: mac_font::name(self.font).map(Arc::from),
            size: (self.size > 0).then(|| Length::points(self.size.into())),
            bold: of(BOLD),
            italic: of(ITALIC),
            outline: of(OUTLINE),
            shadow: of(SHADOW),
            underline: Some(underline.unwrap_or_default()),
            strike: Some(if self.has(STRIKE) { Strike::Single } else { Strike::None }),
            capitals: Some(capitals),
            position: Some(position),
            spacing: Some(Length::points(points)),
            ..CharProps::default()
        }
    }

    /// Along which edges the lines are.
    pub(crate) fn alignment(&self) -> Alignment {
        match (self.has(LEFT), self.has(RIGHT)) {
            (true, true) => Alignment::Justify,
            (true, false) => Alignment::Left,
            (false, true) => Alignment::Right,
            (false, false) => Alignment::Center,
        }
    }

    pub(crate) fn line_spacing(&self) -> LineSpacing {
        match u32::try_from(self.spacing) {
            Ok(0) => LineSpacing::default(),
            Ok(lines) => LineSpacing::Multiple(Lines::new(lines, ONE as u32)),
            Err(_) => LineSpacing::Exactly(fixed(self.spacing.saturating_neg())),
        }
    }
}

/// Points with 16 bits behind the point.
fn fixed(points: i32) -> Length {
    Length::new(points.into(), Unit::per_inch(72 * ONE as u32))
}

/// Looks that nothing is on in.
pub(crate) fn plain() -> CharProps {
    CharProps { font: None, size: None, ..State::default().chars() }
}

/// Where the text of a ruler stands.
pub(crate) fn paras(ruler: &Item<'_>) -> ParaProps {
    let [left, right, first] = [14, 18, 22].map(|at| fixed(ruler.fixed(at)));
    let width = Length::points(ruler.word(12).into());
    let other = |length: Length| Some(length).filter(|length| *length != Length::ZERO);
    // The right edge is that of the column but for a rounding.
    let right = Some(width - right).filter(|&indent| indent >= Length::points(1));
    ParaProps { left: other(left), right, first_line: other(first - left), ..ParaProps::default() }
}

/// The tab stops of a ruler.
pub(crate) fn tabs(ruler: &Item<'_>) -> Vec<TabStop> {
    let count = usize::from(ruler.word(26));
    let tab = |at: usize| {
        let at = 28 + 14 * at;
        let kind = match ruler.byte(at + 12) {
            1 => TabKind::Center,
            2 => TabKind::Right,
            3 => TabKind::Decimal,
            _ => TabKind::Left,
        };
        let leader = match ruler.word(at + 10) {
            0x20 | 0 => TabLeader::None,
            0x2d => TabLeader::Hyphens,
            0x5f => TabLeader::Line,
            0x3d => TabLeader::Equals,
            _ => TabLeader::Dots,
        };
        TabStop { position: fixed(ruler.fixed(at)), kind, leader }
    };
    let mut tabs: Vec<TabStop> = (0..count).filter(|&at| ruler.has(28 + 14 * at + 13)).map(tab).collect();
    tabs.sort_by_key(|tab| tab.position);
    tabs
}

/// How the columns stand: the edges of each, from the edge of what a page has room for.
pub(crate) fn columns(item: &Item<'_>) -> Vec<[Length; 2]> {
    let edges = |at: usize| [28, 32].map(|edge| fixed(item.fixed(edge + 10 * at)));
    let count = usize::from(item.word(16));
    (0..count).filter(|&at| item.has(28 + 10 * at + 7)).map(edges).collect()
}
