//! What holds at a place in the text: fonts, attributes, margins, tab stops.

use std::rc::Rc;
use std::sync::Arc;

use docmeleon_core::{Color, Length, Unit};
use docmeleon_text::*;

use crate::packets::{self, Font};

/// The unit of all measures but those of fonts: 1/1200 inch.
pub(crate) const UNIT: Unit = Unit::per_inch(1200);
/// That of fonts.
const FONT_UNIT: Unit = Unit::per_inch(3600);

pub(crate) fn length(n: i32) -> Length {
    Length::new(i64::from(n), UNIT)
}

/// The attributes, as bits.
pub(crate) const SUPERSCRIPT: u16 = 1 << 5;
pub(crate) const SUBSCRIPT: u16 = 1 << 6;
pub(crate) const OUTLINE: u16 = 1 << 7;
pub(crate) const ITALIC: u16 = 1 << 8;
pub(crate) const SHADOW: u16 = 1 << 9;
pub(crate) const REDLINE: u16 = 1 << 10;
pub(crate) const DOUBLE_UNDERLINE: u16 = 1 << 11;
pub(crate) const BOLD: u16 = 1 << 12;
pub(crate) const STRIKEOUT: u16 = 1 << 13;
pub(crate) const UNDERLINE: u16 = 1 << 14;
pub(crate) const SMALL_CAPS: u16 = 1 << 15;

/// How large text with each of the first five attributes is, in percents of the font, unless the printer has a font for it: extra
/// large, very large, large, small and fine.
const SIZES: [u32; 5] = [200, 150, 120, 80, 60];

/// The font that attributes change.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct BaseFont {
    pub(crate) name: Option<Arc<str>>,
    /// In 3600ths of an inch; 0 if it is not known.
    pub(crate) size: u16,
    pub(crate) flags: u8,
    /// The size with each of the first five attributes.
    sizes: [u16; 5],
}

impl BaseFont {
    /// A font that the printer has no others for.
    pub(crate) fn new(name: Option<Arc<str>>, size: u16, flags: u8) -> BaseFont {
        let sizes = SIZES.map(|percent| (u32::from(size) * percent / 100).min(0xffff) as u16);
        BaseFont { name, size, flags, sizes }
    }

    /// A font of the list, in this size.
    pub(crate) fn of_list(font: &Font<'_>, size: u16, all: &[Font<'_>], name: Arc<str>) -> BaseFont {
        let mut base = BaseFont::new(Some(name), size, font.flags);
        if size == font.size {
            for (i, size) in base.sizes.iter_mut().enumerate() {
                // An entry that is not used may hold anything.
                let other = all.get(usize::from(font.for_attributes[i]));
                if let Some(other) =
                    other.filter(|other| !other.name.is_empty() && (50..36_000).contains(&other.size))
                {
                    *size = other.size;
                }
            }
        }
        base
    }
}

/// A tab stop: its place, what kind it is, and what fills the room before it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Stop {
    pub(crate) place: i32,
    pub(crate) kind: TabKind,
    pub(crate) leader: TabLeader,
}

/// Tab stops.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Ruler {
    /// From the edge of the paper, each once and in their order.
    pub(crate) stops: Vec<Stop>,
    /// The left margin that they go along with, if they do.
    pub(crate) margin: Option<i32>,
}

impl Ruler {
    /// One at every half inch, that go along with the left margin or not.
    pub(crate) fn plain(goes_along: bool) -> Ruler {
        let stop = |n| Stop { place: n * HALF_INCH, kind: TabKind::Left, leader: TabLeader::None };
        Ruler { stops: (0..=28).map(stop).collect(), margin: goes_along.then_some(2 * HALF_INCH) }
    }

    /// These stops, in their order and one at each place.
    pub(crate) fn new(mut stops: Vec<Stop>, margin: Option<i32>) -> Ruler {
        stops.sort_by_key(|stop| stop.place);
        stops.dedup_by_key(|stop| stop.place);
        Ruler { stops, margin }
    }

    /// The stops with this left margin.
    fn at(&self, left: i32) -> impl Iterator<Item = Stop> {
        let along = self.margin.map_or(0, |margin| left - margin);
        self.stops.iter().map(move |stop| Stop { place: stop.place + along, ..*stop })
    }

    /// Those of them that a tab goes to.
    fn places(&self, left: i32) -> impl Iterator<Item = i32> {
        self.at(left).filter(|stop| stop.kind != TabKind::Bar).map(|stop| stop.place)
    }

    /// The stop at this place, if there is one.
    pub(crate) fn stop_at(&self, left: i32, x: i32) -> Option<Stop> {
        self.at(left).find(|stop| (stop.place - x).abs() <= 1)
    }

    /// The first stop of a kind after a place.
    pub(crate) fn next_of(&self, left: i32, x: i32, kind: TabKind) -> Option<i32> {
        self.at(left).find(|stop| stop.place > x && stop.kind == kind).map(|stop| stop.place)
    }

    /// The stop of a kind that is nearest to a place, of those after another one.
    pub(crate) fn nearest(&self, left: i32, x: i32, kind: TabKind, after: i32) -> Option<i32> {
        let stops = self.at(left).filter(|stop| stop.place > after && stop.kind == kind);
        stops.map(|stop| stop.place).min_by_key(|place| place.abs_diff(x))
    }

    /// The first stop after a place, or one at the next half inch.
    pub(crate) fn after(&self, left: i32, x: i32) -> i32 {
        self.places(left).find(|&place| place > x).unwrap_or((x / HALF_INCH + 1) * HALF_INCH)
    }

    /// The last stop before a place.
    pub(crate) fn before(&self, left: i32, x: i32) -> i32 {
        self.places(left).take_while(|&place| place < x).last().unwrap_or(0)
    }

    /// The stops from the left edge of a text, and only those in it if it is known how wide it is.
    pub(crate) fn stops(&self, left: i32, edge: i32, width: Option<i32>) -> Vec<TabStop> {
        self.at(left)
            .map(|stop| Stop { place: stop.place - edge, ..stop })
            .filter(|stop| width.is_none_or(|width| (1..=width).contains(&stop.place)))
            .map(|stop| tab_stop(stop.place, stop.kind, stop.leader))
            .collect()
    }
}

/// The place of the first stop after this one, or after the edge of the text, that a document has there of itself.
fn usual(last: Option<&TabStop>) -> i32 {
    let place = last.map_or(0, |tab| tab.position.in_units(UNIT) as i32);
    (place.max(0) / HALF_INCH + 1) * HALF_INCH
}

/// Leaves out the last stops that are at every half inch, but not the first so many: after the last one a document has such of itself.
pub(crate) fn without_usual(tabs: &mut Vec<TabStop>, kept: usize) {
    while let [before @ .., last] = &tabs[..]
        && tabs.len() > kept
        && *last == tab_stop(usual(before.last()), TabKind::Left, TabLeader::None)
    {
        tabs.pop();
    }
}

/// How far the stops are apart if nothing is said.
pub(crate) const HALF_INCH: i32 = 600;

pub(crate) fn tab_stop(place: i32, kind: TabKind, leader: TabLeader) -> TabStop {
    TabStop { position: length(place), kind, leader }
}

/// What holds at a place.
#[derive(Clone, Debug)]
pub(crate) struct State {
    pub(crate) attributes: u16,
    /// Those of the cell that the text is in.
    pub(crate) cell: u16,
    pub(crate) font: Rc<BaseFont>,
    pub(crate) color: Color,
    pub(crate) language: Option<Arc<str>>,
    /// Bit 0: spaces are underlined too. Bit 1: and tabs.
    pub(crate) underlines: u8,
    /// The left one from the paper's left edge, the right one from its right edge.
    pub(crate) margins: [i32; 2],
    pub(crate) alignment: Alignment,
    /// In 256ths of a line.
    pub(crate) spacing: u16,
    /// 0 for as high as the letters.
    pub(crate) height: u16,
    /// What a hard return adds below its line.
    pub(crate) leading: i16,
    pub(crate) no_lone_lines: bool,
    pub(crate) ruler: Rc<Ruler>,
    /// In a block that stays on one page.
    pub(crate) is_block: bool,
    /// What WordPerfect 5 does not have.
    pub(crate) more: More,
}

/// What fonts show for the letters that a text has.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Signs {
    /// The letters.
    #[default]
    None,
    /// Each a sign of its own.
    All,
    /// Only for the first few codes, as Chicago has them for the keys of a Macintosh.
    Keys,
}

/// What holds at a place in a text of WordPerfect 6 and later, or of WordPerfect for the Macintosh.
#[derive(Clone, Debug, Default)]
pub(crate) struct More {
    /// How much further in than the margins paragraphs start and end, and how much further than that their first lines start.
    pub(crate) indents: [i32; 2],
    pub(crate) first_line: i32,
    /// From line to line in 65536ths of a line, if that is said.
    pub(crate) spacing: Option<u32>,
    /// What comes below each paragraph: 65536ths of a line more than one, and a length.
    pub(crate) lines_below: u32,
    pub(crate) below: i32,
    /// What comes above each, if that can be said.
    pub(crate) above: Option<i32>,
    /// How much higher each line is than it would be.
    pub(crate) lead: i32,
    /// How large text with each of the first five attributes is, in percents of the font, if that is said.
    pub(crate) sizes: Option<[u16; 5]>,
    pub(crate) signs: Signs,
    /// How high lines are at least, or 0.
    pub(crate) least: u16,
    pub(crate) is_hidden: bool,
    /// The colour behind the letters.
    pub(crate) background: Option<Color>,
    /// The kind of line below underlined text, if it is not a plain one.
    pub(crate) line: Option<Underline>,
    pub(crate) hyphenation: Option<bool>,
    pub(crate) is_right_to_left: bool,
    /// The lines around paragraphs, and what is behind them.
    pub(crate) around: Option<Rc<(Option<Borders>, Option<Color>)>>,
}

impl State {
    /// What holds where nothing is said.
    pub(crate) fn new(font: BaseFont, ruler: Ruler) -> State {
        State {
            attributes: 0,
            cell: 0,
            font: Rc::new(font),
            color: Color::Auto,
            language: None,
            underlines: 1,
            margins: [2 * HALF_INCH; 2],
            alignment: Alignment::Justify,
            spacing: 256,
            height: 0,
            leading: 0,
            no_lone_lines: false,
            ruler: Rc::new(ruler),
            is_block: false,
            more: More::default(),
        }
    }

    /// How characters look here.
    pub(crate) fn chars(&self) -> CharProps {
        let has = |bit: u16| (self.attributes | self.cell) & bit != 0;
        let flag = |bit: u8| self.font.flags & bit != 0;
        let size = (0..5).find(|&i| has(1 << i)).map_or(self.font.size, |i| match self.more.sizes {
            Some(sizes) => (u32::from(self.font.size) * u32::from(sizes[i]) / 100).min(0xffff) as u16,
            None => self.font.sizes[i],
        });
        let underline = match (has(DOUBLE_UNDERLINE), has(UNDERLINE), self.underlines & 1) {
            (true, ..) => Underline::Double,
            (_, true, 0) => Underline::Words,
            (_, true, _) if self.more.line.is_some() => self.more.line.unwrap_or_default(),
            (_, true, _) => Underline::Single,
            _ => Underline::None,
        };
        let position = match (has(SUPERSCRIPT), has(SUBSCRIPT)) {
            (true, _) => Position::Super,
            (_, true) => Position::Sub,
            _ => Position::Normal,
        };
        let is_small = has(SMALL_CAPS) || flag(packets::SMALL_CAPS);
        CharProps {
            font: self.font.name.clone(),
            size: (size > 0).then(|| Length::new(i64::from(size), FONT_UNIT)),
            bold: Some(has(BOLD) || self.font.flags & packets::WEIGHT >= packets::DEMI_BOLD),
            italic: Some(has(ITALIC) || flag(packets::ITALIC)),
            underline: Some(underline),
            strike: Some(if has(STRIKEOUT) { Strike::Single } else { Strike::None }),
            outline: Some(has(OUTLINE) || flag(packets::OUTLINE)),
            shadow: Some(has(SHADOW) || flag(packets::SHADOW)),
            capitals: Some(if is_small { Capitals::Small } else { Capitals::None }),
            hidden: self.more.is_hidden.then_some(true),
            color: Some(self.color),
            background: self.more.background,
            position: Some(position),
            language: self.language.clone(),
            ..CharProps::default()
        }
    }

    /// How high a line is, about.
    fn line(&self) -> i32 {
        // Letters are a sixth higher than their size, and that is in smaller units.
        if self.height > 0 { self.height.into() } else { i32::from(self.font.size) * 7 / 18 }
    }

    /// How paragraphs stand here, but for their edges and tab stops.
    pub(crate) fn paras(&self) -> ParaProps {
        let line = self.line();
        let line_spacing = match self.height {
            0 if self.more.least > 0 => LineSpacing::AtLeast(length(self.more.least.into())),
            0 if self.more.lead != 0 && line > 0 => {
                // In parts of the line that is meant.
                let higher = line.saturating_add(self.more.lead).max(0) as u32;
                let spacing = self.more.spacing.unwrap_or(0x1_0000);
                LineSpacing::Multiple(Lines::new(
                    (higher * 16).saturating_mul(spacing >> 8),
                    line as u32 * 16 * 256,
                ))
            }
            0 => LineSpacing::Multiple(match self.more.spacing {
                Some(spacing) => Lines::new(spacing, 0x1_0000),
                None => Lines::new(u32::from(self.spacing), 256),
            }),
            height => LineSpacing::Exactly(length(height.into()).scaled(self.spacing.into(), 256)),
        };
        let lines_below = (i64::from(line) * i64::from(self.more.lines_below) + 0x8000) >> 16;
        let below = i32::from(self.leading) + self.more.below + lines_below as i32;
        ParaProps {
            alignment: Some(self.alignment),
            left: Some(Length::ZERO),
            right: Some(Length::ZERO),
            first_line: Some(Length::ZERO),
            above: self.more.above.map(|above| length(above.max(0))),
            below: Some(length(below.max(0))),
            line_spacing: Some(line_spacing),
            tabs: Some(Vec::new()),
            keep_together: Some(self.is_block),
            keep_with_next: Some(false),
            widow_control: Some(self.no_lone_lines),
            right_to_left: self.more.is_right_to_left.then_some(true),
            borders: self.more.around.as_ref().and_then(|around| around.0),
            background: self.more.around.as_ref().and_then(|around| around.1),
            hyphenation: self.more.hyphenation,
            ..ParaProps::default()
        }
    }
}

/// The name of a font's family: what the printer's file calls it, without its size, its weight and what is in brackets.
pub(crate) fn family(name: &str) -> Arc<str> {
    let mut bare = String::new();
    let mut depth = 0u32;
    for c in name.chars() {
        match c {
            '(' => depth += 1,
            ')' => depth = depth.saturating_sub(1),
            c if depth == 0 => bare.push(c),
            _ => {}
        }
    }
    let is_number = |word: &str| !word.is_empty() && word.chars().all(|c| c.is_ascii_digit() || c == '.');
    let is_size = |word: &str| {
        let word = word.to_ascii_lowercase();
        word.strip_suffix("cpi").or_else(|| word.strip_suffix("pt")).is_some_and(is_number)
    };
    let is_look = |word: &str| {
        ["bold", "italic", "oblique", "bolditalic", "boldoblique", "demibold"]
            .iter()
            .any(|look| look.eq_ignore_ascii_case(word))
    };
    let mut words: Vec<&str> = Vec::new();
    for word in bare.split_whitespace() {
        if word.eq_ignore_ascii_case("pitch") && words.last().is_some_and(|last| is_number(last)) {
            words.pop();
        } else if !is_size(word) && !is_look(word) {
            words.push(word);
        }
    }
    let mut family = words.join(" ");
    // PostScript's names have it after a hyphen.
    if let Some((first, look)) = family.rsplit_once('-')
        && !first.is_empty()
        && (is_look(look) || look.eq_ignore_ascii_case("roman"))
    {
        family.truncate(first.len());
    }
    if family.is_empty() { Arc::from(name.trim()) } else { Arc::from(family) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_of_families() {
        for (name, expected) in [
            ("Courier 10cpi", "Courier"),
            ("Courier 10 Pitch", "Courier"),
            ("CG Times Bold (Scalable)", "CG Times"),
            ("TmsRmn  8pt (B)", "TmsRmn"),
            ("Times-Roman", "Times"),
            ("Helvetica-BoldOblique", "Helvetica"),
            ("Bits Charter Roman 12pt (HP Roman 8) (FW)", "Bits Charter Roman"),
            ("Line Printer 16.67cpi", "Line Printer"),
            ("Times New Roman  (TT)", "Times New Roman"),
            ("Bold", "Bold"),
            ("", ""),
        ] {
            assert_eq!(&*family(name), expected);
        }
    }

    #[test]
    fn stops_from_the_edge() {
        let old = Ruler::plain(false);
        let usual = |ruler: &Ruler, left: i32, width: i32| {
            let mut stops = ruler.stops(left, left, Some(width));
            without_usual(&mut stops, 0);
            stops
        };
        assert_eq!(usual(&old, 1200, 7800), []);
        // With another margin the stops of WordPerfect 5.0 stay where they are, and those of 5.1 go along.
        let places =
            |ruler: &Ruler| usual(ruler, 1560, 1000).iter().map(|stop| stop.position).collect::<Vec<_>>();
        assert_eq!(places(&old), [length(240), length(840)]);
        assert_eq!(places(&Ruler::plain(true)), []);
        assert_eq!(
            (old.after(1200, 1200), old.after(1200, 1799), old.before(1200, 1800)),
            (1800, 1800, 1200)
        );
        assert_eq!(old.after(1200, 20_000), 20_400);
    }
}
