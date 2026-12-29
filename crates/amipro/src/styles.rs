//! What the styles of a file say of letters and paragraphs.

use docmeleon_core::{Color, How, Length, Rgb, What};
use docmeleon_text::{
    Alignment, Border, BorderKind, Borders, Capitals, CharProps, LineSpacing, Lines, ParaProps, Position,
    Sides, Strike, TabKind, TabLeader, TabStop, Underline,
};

use crate::codes::number;
use crate::file::Node;

/// Where the edges of a paragraph are, in twips from those of the text.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Indents {
    /// The left edge of all lines.
    pub(crate) all: i64,
    /// How much further in the first line is, and the others.
    pub(crate) first: i64,
    pub(crate) rest: i64,
    pub(crate) right: i64,
}

/// What a style says, apart from its font's name and what stands before its paragraphs.
#[derive(Clone, Debug, Default)]
pub(crate) struct Look {
    pub(crate) chars: CharProps,
    /// How its paragraphs stand, without their edges and tab stops.
    pub(crate) paras: ParaProps,
    pub(crate) indents: Indents,
    /// Its own tab stops, if it has any.
    pub(crate) tabs: Option<Vec<TabStop>>,
    /// Its paragraphs are on a page with what comes before them.
    pub(crate) keeps_with_previous: bool,
    /// They start a column, or what comes after them starts a page or a column.
    pub(crate) column_before: bool,
    pub(crate) page_after: bool,
    pub(crate) column_after: bool,
    pub(crate) loses: Vec<(What, How)>,
}

/// What characters are where nothing is said of them.
pub(crate) fn plain_chars() -> CharProps {
    CharProps {
        bold: Some(false),
        italic: Some(false),
        underline: Some(Underline::None),
        strike: Some(Strike::None),
        capitals: Some(Capitals::None),
        color: Some(Color::Auto),
        position: Some(Position::Normal),
        ..CharProps::default()
    }
}

/// How a paragraph stands where nothing is said of it.
pub(crate) fn plain_paras() -> ParaProps {
    ParaProps {
        alignment: Some(Alignment::Left),
        left: Some(Length::ZERO),
        right: Some(Length::ZERO),
        first_line: Some(Length::ZERO),
        above: Some(Length::ZERO),
        below: Some(Length::ZERO),
        line_spacing: Some(LineSpacing::default()),
        tabs: Some(Vec::new()),
        keep_together: Some(false),
        keep_with_next: Some(false),
        page_break_before: Some(false),
        outline_level: Some(0),
        borders: Some(Borders::default()),
        hyphenation: Some(false),
        ..ParaProps::default()
    }
}

/// A colour from its number, which has red in its lowest byte. Black is what letters have of themselves.
pub(crate) fn color(number: i64) -> Color {
    match number & 0xff_ffff {
        0 => Color::Auto,
        number => Color::Rgb(Rgb::from_bytes([number as u8, (number >> 8) as u8, (number >> 16) as u8])),
    }
}

/// A line by its number in the program's list.
pub(crate) fn border(style: i64, color: Color) -> Option<Border> {
    let (kind, eighths) = match style {
        1 => (BorderKind::Single, 2),
        2..=7 => (BorderKind::Single, 8 * (style - 1)),
        8 => (BorderKind::Double, 8),
        9 => (BorderKind::Double, 16),
        // A thin line beside a thick one, or between two.
        10..=12 => (BorderKind::Double, 16),
        _ => return None,
    };
    Some(Border { kind, width: Length::points(1).scaled(eighths, 8), color })
}

/// Tab stops from pairs of a kind and a place, which can be more or fewer than are said to be there.
pub(crate) fn tabs(count: i64, mut values: impl Iterator<Item = i64>) -> Vec<TabStop> {
    let mut tabs = Vec::new();
    for _ in 0..count.clamp(0, 200) {
        let (Some(kind), Some(place)) = (values.next(), values.next()) else { break };
        let position = Length::twips(place.clamp(0, 31_680));
        let leader = match kind & 0xc000 {
            0x4000 => TabLeader::Hyphens,
            0x8000 => TabLeader::Dots,
            0xc000 => TabLeader::Line,
            _ => TabLeader::None,
        };
        let kind = match kind & 0xff {
            1 => TabKind::Left,
            2 => TabKind::Center,
            3 => TabKind::Right,
            4 => TabKind::Decimal,
            _ => continue,
        };
        tabs.push(TabStop { position, kind, leader });
    }
    tabs.sort_by_key(|tab| tab.position);
    tabs.dedup_by_key(|tab| tab.position);
    tabs
}

/// How far these stops are apart, if they are no more than those that are there without any: each as far from the next.
pub(crate) fn regular(tabs: &[TabStop]) -> Option<Length> {
    let step = tabs.first()?.position;
    let is_regular = |(at, tab): (i64, &TabStop)| {
        // The program counts in dots of the screen or of centimetres, and is a little off.
        let off = tab.position.smallest() - (at + 1) * step.smallest();
        tab.kind == TabKind::Left
            && tab.leader == TabLeader::None
            && off.abs() <= Length::points(1).smallest()
    };
    (step > Length::points(4) && (0..).zip(tabs).all(is_regular)).then_some(step)
}

/// The line below letters, by the bits that styles have for their looks.
pub(crate) fn underline(looks: i64) -> Option<Underline> {
    match looks {
        _ if looks & 64 != 0 => Some(Underline::Double),
        _ if looks & 8 != 0 => Some(Underline::Words),
        _ if looks & 4 != 0 => Some(Underline::Single),
        _ => None,
    }
}

/// Line spacing by the amount that a mark or a style has: so many twips, or one of three below zero.
pub(crate) fn spacing(amount: i64) -> Option<LineSpacing> {
    let lines = |halves: u32| Some(LineSpacing::Multiple(Lines::new(halves, 2)));
    match amount {
        -1 => lines(2),
        -2 => lines(3),
        -3 => lines(4),
        1..=31_680 => Some(LineSpacing::Exactly(Length::twips(amount))),
        _ => None,
    }
}

impl Look {
    /// What a style says.
    pub(crate) fn of(tag: &Node<'_>) -> Look {
        let mut look = Look::default();
        look.letters(tag);
        look.alignment(tag);
        look.room(tag);
        look.breaks(tag);
        look.lines(tag);
        let mut values = tag.after.iter().skip(1).map(|line| number(line));
        let count = values.next().unwrap_or(0);
        let own = tabs(count, values);
        look.tabs = (!own.is_empty()).then_some(own);
        look
    }

    fn letters(&mut self, tag: &Node<'_>) {
        const UNKNOWN: i64 = 0x3fff & !0b1_0101_1111;
        let Some(font) = tag.child("fnt") else { return };
        let options = font.number(3);
        let has = |bit: i64| options & bit != 0;
        self.chars.bold = Some(has(1));
        self.chars.italic = Some(has(2));
        self.chars.underline = Some(underline(options).unwrap_or_default());
        self.chars.capitals = Some(if has(16) { Capitals::All } else { Capitals::None });
        self.chars.position = Some(if has(256) { Position::Super } else { Position::Normal });
        self.chars.color = Some(color(font.number(2)));
        self.chars.size = size(font.number(1));
        if options & UNKNOWN != 0 {
            self.loses.push((What::CharacterFormat, How::Dropped));
        }
    }

    fn alignment(&mut self, tag: &Node<'_>) {
        let Some(node) = tag.child("algn") else { return };
        let options = node.number(0);
        self.paras.alignment = Some(match options {
            _ if options & 8 != 0 => Alignment::Justify,
            _ if options & 4 != 0 => Alignment::Center,
            _ if options & 2 != 0 => Alignment::Right,
            _ => Alignment::Left,
        });
        self.paras.hyphenation = Some(options & 256 != 0);
        let place = |line: usize| node.number(line).clamp(-31_680, 31_680);
        self.indents = Indents { all: place(2), first: place(3), rest: place(4), right: 0 };
        if options & 16 != 0 {
            self.indents.right = self.indents.all;
        }
    }

    fn room(&mut self, tag: &Node<'_>) {
        let Some(node) = tag.child("spc") else { return };
        let options = node.number(0);
        self.paras.line_spacing = match options {
            _ if options & 8 != 0 => spacing(node.number(1).max(0)),
            _ if options & 4 != 0 => spacing(-3),
            _ if options & 2 != 0 => spacing(-2),
            _ => spacing(-1),
        };
        let room = |line: usize| Some(Length::twips(node.number(line).clamp(0, 31_680)));
        self.paras.above = room(3);
        self.paras.below = room(4);
        // How close its letters stand, in hundredths of what is usual.
        if !matches!(node.number(6), 0 | 100) {
            self.loses.push((What::CharacterFormat, How::Dropped));
        }
    }

    fn breaks(&mut self, tag: &Node<'_>) {
        let Some(node) = tag.child("brk") else { return };
        let has = |bit: i64| node.number(0) & bit != 0;
        self.paras.page_break_before = Some(has(1));
        self.page_after = has(2);
        self.paras.keep_together = Some(!has(4));
        self.keeps_with_previous = has(8);
        self.paras.keep_with_next = Some(has(16));
        self.column_before = has(128);
        self.column_after = has(256);
    }

    /// The lines above and below.
    fn lines(&mut self, tag: &Node<'_>) {
        let Some(node) = tag.child("line") else { return };
        let has = |bit: i64| node.number(0) & bit != 0;
        let of = |is_there: bool, line: usize| {
            is_there.then(|| border(node.number(line), color(node.number(3)))).flatten()
        };
        let sides = Sides { top: of(has(1), 5), bottom: of(has(2), 6), ..Sides::<Option<Border>>::default() };
        let room = |border: Option<Border>, line: usize| {
            border.map_or(Length::ZERO, |_| Length::twips(node.number(line).clamp(0, 1440)))
        };
        let room = Sides { top: room(sides.top, 7), bottom: room(sides.bottom, 8), ..Sides::default() };
        if sides.top.or(sides.bottom).is_some() && (has(4) || has(16)) {
            // As long as the text, or of a length of their own.
            self.loses.push((What::ParagraphFormat, How::Approximated));
        }
        self.paras.borders = Some(Borders { sides, between: None, room });
    }
}

/// The size of letters, if it can be.
pub(crate) fn size(twips: i64) -> Option<Length> {
    (1..=32_760).contains(&twips).then(|| Length::twips(twips))
}
