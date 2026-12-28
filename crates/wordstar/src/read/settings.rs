//! What holds at a place in a text: margins, tab stops, fonts, and the pages.

use docmeleon_core::Unit;

use super::*;
use crate::file::{Font, INHERITED};

/// The unit of places in a line: 1/1800 inch.
pub(crate) const ACROSS: Unit = Unit::per_inch(1800);
/// The places that commands name when this crate writes them: whole hundredths of an inch.
pub(crate) const HUNDREDTH: Unit = Unit::per_inch(100);
/// A column of the letters that a text has if it does not say others, and a line of them.
const COLUMN: Length = Length::from_smallest(91_440);
pub(crate) const LINE: Length = Length::points(12);

/// Lines are at least so long.
pub(crate) const LEAST: Length = Length::points(36);

/// Where lines end if a text does not say it.
pub(crate) const RIGHT: Length = Length::points(468);

/// Print controls that are switched on and off, and what styles have a bit for.
pub(super) const BOLD: u16 = 1;
pub(super) const DOUBLE: u16 = 2;
pub(super) const UNDERLINE: u16 = 4;
pub(super) const ITALIC: u16 = 8;
pub(super) const SUPER: u16 = 16;
pub(super) const SUB: u16 = 32;
pub(super) const STRIKE: u16 = 64;
const OF_STYLES: [(u16, u16); 7] = [
    (1, STRIKE),
    (1 << 1, DOUBLE),
    (1 << 3, UNDERLINE),
    (1 << 4, SUB),
    (1 << 5, SUPER),
    (1 << 6, BOLD),
    (1 << 7, ITALIC),
];

/// What letters look like.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Look {
    pub(super) controls: u16,
    pub(super) underlines_spaces: bool,
    pub(super) font: Option<Font>,
    /// The size of a text without a font, by how wide its letters are.
    pub(super) size: Option<Length>,
    pub(super) color: u8,
    pub(super) style: Option<StyleId>,
}

impl Look {
    /// The same with everything that a text without any code has.
    pub(super) fn plain() -> CharProps {
        CharProps { font: None, size: None, ..Look::default().props() }
    }

    pub(super) fn props(self) -> CharProps {
        let has = |control: u16| self.controls & control != 0;
        let font = self.font.and_then(|font| fonts::name(font.typestyle)).unwrap_or(FONT);
        let size = self.font.map(|font| Length::twips(font.height.into())).or(self.size).unwrap_or(SIZE);
        let white = Color::Rgb(Rgb::WHITE);
        let (color, background) = match self.color {
            0 => (Color::Auto, Color::Auto),
            fonts::WHITE_ON_BLACK => (white, Color::Rgb(Rgb::BLACK)),
            number => (fonts::color(number).map_or(Color::Auto, Color::Rgb), Color::Auto),
        };
        CharProps {
            font: Some(font.into()),
            size: Some(size),
            bold: Some(has(BOLD | DOUBLE)),
            italic: Some(has(ITALIC)),
            underline: Some(match (has(UNDERLINE), self.underlines_spaces) {
                (false, _) => Underline::None,
                (true, true) => Underline::Single,
                (true, false) => Underline::Words,
            }),
            strike: Some(if has(STRIKE) { Strike::Single } else { Strike::None }),
            position: Some(match (has(SUPER), has(SUB)) {
                (true, false) => Position::Super,
                (false, true) => Position::Sub,
                _ => Position::Normal,
            }),
            color: Some(color),
            background: Some(background),
            ..CharProps::default()
        }
    }

    /// The set that the letters are from.
    pub(super) fn page(self) -> u16 {
        if self.font.is_some_and(|font| fonts::is_latin(font.typestyle)) { LATIN } else { PC }
    }
}

/// The lines of the header or the footer: of all pages, of those with an odd number, and of those with an even one.
pub(super) type Band = [[Option<Paragraph>; 5]; 3];

/// All that commands and styles set.
#[derive(Clone)]
pub(super) struct Settings {
    /// Where lines begin and end, and where a first line begins if it is not there.
    pub(super) left: Length,
    pub(super) right: Length,
    pub(super) first: Option<Length>,
    /// The tab stops, if they are others than WordStar's own.
    pub(super) tabs: Option<Arc<[TabStop]>>,
    pub(super) alignment: Option<Alignment>,
    pub(super) is_centered: bool,
    pub(super) spacing: Option<u8>,
    pub(super) line_height: Option<Length>,
    /// How wide a column is, for measures without a unit.
    pub(super) column: Length,
    pub(super) look: Look,
    // The pages.
    pub(super) offset: Length,
    pub(super) length: Length,
    pub(super) top: Length,
    pub(super) bottom: Length,
    pub(super) header_margin: Length,
    pub(super) footer_margin: Length,
    pub(super) is_wide: bool,
    pub(super) columns: u16,
    pub(super) gap: Length,
    pub(super) bands: Arc<[Band; 2]>,
    pub(super) has_numbers: bool,
}

impl Settings {
    pub(super) fn new(_: Version) -> Settings {
        Settings {
            left: Length::ZERO,
            right: RIGHT,
            first: None,
            tabs: None,
            alignment: None,
            is_centered: false,
            spacing: None,
            line_height: None,
            column: COLUMN,
            look: Look::default(),
            offset: COLUMN.scaled(8, 1),
            length: Length::points(792),
            top: LINE.scaled(3, 1),
            bottom: LINE.scaled(8, 1),
            header_margin: LINE.scaled(2, 1),
            footer_margin: LINE.scaled(2, 1),
            is_wide: false,
            columns: 1,
            gap: COLUMN.scaled(5, 1),
            bands: Arc::default(),
            has_numbers: true,
        }
    }

    /// Takes what a style says.
    pub(super) fn take(&mut self, known: &Known) {
        let style = &known.style;
        let across = |at: u16| Length::new(at.into(), ACROSS);
        self.look.style = known.id;
        self.left = style.left.map_or(self.left, across);
        self.right = style.right.map_or(self.right, across);
        match style.first {
            Some(INHERITED) => self.first = None,
            Some(first) => self.first = Some(across(first)),
            None => {}
        }
        if let Some((tabs, decimals)) = &style.tabs {
            self.tabs = own_tabs(stops(tabs, decimals));
        }
        if let Some(alignment) = alignment(style.alignment) {
            (self.alignment, self.is_centered) = (Some(alignment), false);
        }
        self.line_height = match style.line_height {
            Some(height) => Some(Length::twips(height.into())).filter(|&height| height != LINE),
            None => self.line_height,
        };
        self.spacing = style.line_spacing.or(self.spacing);
        self.look.font = style.font.or(self.look.font);
        self.look.color = style.color.unwrap_or(self.look.color);
        let [on, off] = style.attributes;
        for (bit, control) in OF_STYLES {
            if on & bit != 0 {
                self.look.controls |= control;
            } else if off & bit != 0 {
                self.look.controls &= !control;
            }
        }
    }

    /// From line to line, for a paragraph with so many lines between its own.
    pub(super) fn line_spacing(&self, between: Option<usize>) -> LineSpacing {
        let counted = between.map(|lines| lines.min(8) as u8 + 1);
        let lines = self.spacing.or(counted).unwrap_or(1);
        match self.line_height {
            Some(height) => LineSpacing::Exactly(height.scaled(lines.into(), 1)),
            None => LineSpacing::Multiple(Lines::new(lines.into(), 1)),
        }
    }
}

/// The tab stops that WordStar has by itself: at every half inch but not at the right margin.
pub(crate) fn plain_tabs() -> Vec<TabStop> {
    let at = |n: i64| TabStop { position: EACH_TAB.scaled(n, 1), ..TabStop::default() };
    (1..=11).map(at).collect()
}

/// Tab stops in their order, or nothing for WordStar's own.
pub(super) fn own_tabs(mut stops: Vec<TabStop>) -> Option<Arc<[TabStop]>> {
    stops.retain(|stop| stop.position > Length::ZERO);
    stops.sort_by_key(|stop| stop.position);
    stops.dedup_by_key(|stop| stop.position);
    (stops != plain_tabs()).then(|| stops.into())
}

fn stops(tabs: &[u16], decimals: &[u16]) -> Vec<TabStop> {
    let of = |kind: TabKind| {
        move |&at: &u16| TabStop { position: Length::new(at.into(), ACROSS), kind, leader: TabLeader::None }
    };
    tabs.iter().map(of(TabKind::Left)).chain(decimals.iter().map(of(TabKind::Decimal))).collect()
}

fn alignment(number: i8) -> Option<Alignment> {
    Some(match number {
        0 => Alignment::Left,
        1 => Alignment::Justify,
        -2 => Alignment::Center,
        -3 => Alignment::Right,
        _ => return None,
    })
}

/// What paragraphs have if nothing is said.
pub(super) fn plain_paras() -> ParaProps {
    ParaProps {
        alignment: Some(Alignment::Left),
        left: Some(Length::ZERO),
        right: Some(Length::ZERO),
        first_line: Some(Length::ZERO),
        line_spacing: Some(LineSpacing::default()),
        ..ParaProps::default()
    }
}

/// What a style says, with the place where its lines end as its right edge.
pub(super) fn of_style(style: &file::Style) -> (CharProps, ParaProps) {
    let across = |at: u16| Length::new(at.into(), ACROSS);
    let [on, off] = style.attributes;
    let said = |control: u16| {
        let has = |bits: u16| OF_STYLES.iter().any(|&(bit, own)| own & control != 0 && bits & bit != 0);
        has(on) || has(off)
    };
    let mut look = Look { font: style.font, color: style.color.unwrap_or(0), ..Look::default() };
    for (bit, control) in OF_STYLES {
        look.controls |= if on & bit != 0 { control } else { 0 };
    }
    let all = look.props();
    let chars = CharProps {
        font: all.font.filter(|_| style.font.is_some()),
        size: all.size.filter(|_| style.font.is_some()),
        bold: all.bold.filter(|_| said(BOLD | DOUBLE)),
        italic: all.italic.filter(|_| said(ITALIC)),
        underline: all.underline.filter(|_| said(UNDERLINE)),
        strike: all.strike.filter(|_| said(STRIKE)),
        position: all.position.filter(|_| said(SUPER | SUB)),
        color: all.color.filter(|_| style.color.is_some()),
        background: all.background.filter(|_| style.color.is_some()),
        ..CharProps::default()
    };
    let left = style.left.map(across);
    let first = style.first.map(|first| {
        let left = left.unwrap_or_default();
        if first == INHERITED { Length::ZERO } else { across(first) - left }
    });
    let mut settings = Settings::new(Version::V55);
    settings.spacing = style.line_spacing;
    settings.line_height =
        style.line_height.map(|height| Length::twips(height.into())).filter(|&height| height != LINE);
    let has_spacing = style.line_spacing.is_some() || style.line_height.is_some();
    let paras = ParaProps {
        alignment: alignment(style.alignment),
        left,
        right: style.right.map(across),
        first_line: first,
        tabs: style
            .tabs
            .as_ref()
            .and_then(|(tabs, decimals)| own_tabs(stops(tabs, decimals)))
            .map(|t| t.to_vec()),
        line_spacing: has_spacing.then(|| settings.line_spacing(None)),
        ..ParaProps::default()
    };
    (chars, paras)
}
