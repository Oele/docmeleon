//! How paragraphs stand.

use docmeleon_core::Length;
use docmeleon_text::{Alignment, LineSpacing, ParaProps, TabKind, TabLeader, TabStop};

use crate::file::{Stop, Style};
use crate::looks::DOT;

/// The outer edge of a page.
const OUTER: u8 = 5;

/// What the file says of a line, in dots.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Line {
    /// How much is free at its left and at its right.
    pub sides: [u16; 2],
    pub height: u16,
    pub alignment: u8,
}

/// A tab in the text: where the line or the tab before it ended, in dots, and to which stop of its set it went, if there is one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Tab {
    pub kind: u8,
    pub from: i32,
    pub to: Option<usize>,
}

/// What the file says of a paragraph.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Shape<'a> {
    pub style: Option<&'a Style<'a>>,
    pub lines: &'a [Line],
    /// Where the first line begins and where the others do, and how much is free at their right.
    pub indents: Option<[u16; 3]>,
    /// How high its lines are, and the last one.
    pub heights: Option<[u16; 2]>,
    /// Its level as a heading, counted from 0.
    pub level: Option<u8>,
    pub is_odd_page: bool,
    pub is_empty: bool,
    /// How high its font is, in dots.
    pub natural: u16,
    /// The tab stops that are there, and the tabs that go to them.
    pub stops: &'a [Stop],
    pub tabs: &'a [Tab],
    /// How much more is free at the left and at the right than in the text.
    pub shift: [i32; 2],
}

/// What a style says of paragraphs, with everything that they may not have.
pub(crate) fn of_style(style: &Style<'_>, stops: &[Stop]) -> ParaProps {
    let [first, others, right] = style.indents().map(|points| Length::points(points.into()));
    let [line, last] = style.heights().map(|points| Length::points(points.into()));
    let is_fixed = line != Length::ZERO;
    ParaProps {
        left: Some(others),
        first_line: Some(first - others),
        right: Some(right),
        alignment: Some(alignment(style.alignment())),
        line_spacing: Some(if is_fixed { LineSpacing::Exactly(line) } else { LineSpacing::default() }),
        below: Some(if is_fixed && last > line { last - line } else { Length::ZERO }),
        outline_level: Some(style.heading().map_or(0, outline)),
        tabs: Some(stops.iter().filter_map(stop).collect()),
        ..plain()
    }
}

/// What is meant where nothing is said.
pub(crate) fn plain() -> ParaProps {
    ParaProps {
        alignment: Some(Alignment::Left),
        left: Some(Length::ZERO),
        right: Some(Length::ZERO),
        first_line: Some(Length::ZERO),
        below: Some(Length::ZERO),
        line_spacing: Some(LineSpacing::default()),
        tabs: Some(Vec::new()),
        page_break_before: Some(false),
        outline_level: Some(0),
        ..ParaProps::default()
    }
}

/// The level of a heading, counted from 1.
fn outline(level: u8) -> u8 {
    level.min(8) + 1
}

fn alignment(number: u8) -> Alignment {
    match number {
        1 => Alignment::Justify,
        2 => Alignment::Right,
        3 => Alignment::Center,
        _ => Alignment::Left,
    }
}

impl Shape<'_> {
    /// Whether left and right change places with the pages, which no document of today can say.
    pub(crate) fn is_mirrored(&self) -> bool {
        self.style.is_some_and(|style| style.is_mirrored() || style.alignment() == OUTER)
    }

    /// What a document says of it, and whether it is the same with that.
    pub(crate) fn props(&self) -> (ParaProps, bool) {
        let first = self.lines.first().copied().unwrap_or_default();
        let is_outer = self.style.is_some_and(|style| style.alignment() == OUTER);
        let shown = if is_outer && matches!(first.alignment, 0 | 2) { 0 } else { first.alignment };
        let [begin, mut others, right] = self.indents();
        // Where all lines but the first begin, programs of today have a tab stop. This one has not.
        let is_caught = self.tabs.iter().any(|tab| {
            let to = tab.to.and_then(|to| self.stops.get(to)).map_or(i32::MAX, place);
            (i64::from(tab.from) + 1..i64::from(to) - 1).contains(&others.in_units(DOT))
        });
        let is_exact = !is_caught || others <= begin || self.lines.len() == 1;
        if is_caught && self.lines.len() == 1 {
            others = begin;
        }
        let (line_spacing, below) = self.heights();
        let is_heading = self.style.is_none_or(|style| style.heading().is_some());
        let props = ParaProps {
            alignment: Some(alignment(shown)),
            left: Some(others + Length::new(self.shift[0].into(), DOT)),
            first_line: Some(begin - others),
            right: Some(right + Length::new(self.shift[1].into(), DOT)),
            line_spacing: Some(line_spacing),
            below: Some(below),
            outline_level: Some(self.level.filter(|_| is_heading).map_or(0, outline)),
            tabs: self.stops(),
            ..plain()
        };
        (props, is_exact)
    }

    /// Where the first line begins, where the others do, and how much is free at the right. The file has dots, which were made of the
    /// points of a style: if they are those of the style, its points are what was meant.
    fn indents(&self) -> [Length; 3] {
        let style = self.style.map(Style::indents);
        let is_mirrored = self.style.is_some_and(Style::is_mirrored);
        // Left and right change places with the pages. A few lines are still as on the page where they were before.
        let sides = |line: &Line, points: usize| {
            let [left, right] = line.sides;
            let is_style = |[left, right]: [u16; 2]| {
                style.is_some_and(|of| is_same(left, of[points]) && is_same(right, of[2]))
            };
            let is_turned = is_style([right, left]) || self.is_odd_page && !is_style([left, right]);
            if is_mirrored && is_turned { [right, left] } else { [left, right] }
        };
        let [first, right] = self.lines.first().map_or([0; 2], |line| sides(line, 0));
        let second = self.lines.get(1).map(|line| sides(line, 1)[0]);
        let dots = self.indents.filter(|_| !is_mirrored).unwrap_or([first, second.unwrap_or(first), right]);
        let mut lengths = std::array::from_fn(|n| length(dots[n], style.map(|points| points[n])));
        // Where a paragraph of one line would go on, only its style tells.
        if self.indents.is_none()
            && second.is_none()
            && let Some(points) = style.filter(|points| is_same(first, points[0]))
        {
            lengths[1] = Length::points(points[1].into());
        }
        lengths
    }

    /// From line to line, and the room below.
    fn heights(&self) -> (LineSpacing, Length) {
        let style = self.style.map(Style::heights);
        let first = self.lines.first().map_or(0, |line| line.height);
        let last = self.lines.last().map_or(0, |line| line.height);
        let of_font = [0, self.natural];
        let [line, last] = match (self.heights, style) {
            (Some(heights), _) => heights,
            _ if self.lines.len() > 1 => [first, last],
            // The only line is the last one.
            (_, Some([line, end])) if !self.is_empty && is_same(last, end) => {
                [(u32::from(line) * 5 / 4).min(u16::MAX.into()) as u16, last]
            }
            _ if !self.is_empty && last > self.natural.saturating_mul(3) / 2 => [0, last],
            _ => [last, last],
        };
        let room = |line: u16| last.saturating_sub(line);
        if line == 0 {
            // The font says how high its lines are.
            let room = if last == 0 { 0 } else { room(of_font[1]) };
            return (LineSpacing::default(), Length::new(room.into(), DOT));
        }
        let [of_line, of_last] = [0, 1].map(|n| style.map(|points| points[n]));
        let height = length(line, of_line);
        let is_as_style = room(line) > 0 && of_last.is_some_and(|points| is_same(last, points));
        let below =
            if is_as_style { length(last, of_last) - height } else { Length::new(room(line).into(), DOT) };
        (LineSpacing::Exactly(height), below)
    }

    /// The tab stops, if there are tabs. In the program a tab says itself to which kind of stop it goes, and passes the others: those
    /// are left out.
    fn stops(&self) -> Option<Vec<TabStop>> {
        if self.tabs.is_empty() {
            return None;
        }
        let is_passed = |stop: &Stop| {
            let is_between = |tab: &Tab| {
                let to = tab.to.and_then(|to| self.stops.get(to)).map_or(i32::MAX, place);
                tab.kind != stop.kind && (tab.from + 1..=to).contains(&place(stop))
            };
            self.tabs.iter().any(is_between)
        };
        let is_wanted = |stop: &Stop| self.tabs.iter().any(|tab| tab.kind == stop.kind) && !is_passed(stop);
        Some(self.stops.iter().filter(|stop| is_wanted(stop)).filter_map(stop).collect())
    }
}

/// Whether dots are what the program makes of points.
fn is_same(dots: u16, points: u16) -> bool {
    (i32::from(dots) * 4 - i32::from(points) * 5).abs() < 4
}

fn length(dots: u16, points: Option<u16>) -> Length {
    match points {
        Some(points) if is_same(dots, points) => Length::points(points.into()),
        _ => Length::new(dots.into(), DOT),
    }
}

/// Where a stop is, in dots.
pub(crate) fn place(stop: &Stop) -> i32 {
    i32::from(stop.place) * 5 / 4
}

fn stop(stop: &Stop) -> Option<TabStop> {
    let kind = match stop.kind {
        9 => TabKind::Left,
        10 => TabKind::Decimal,
        11 => TabKind::Right,
        17 => TabKind::Center,
        _ => return None,
    };
    let leader = if stop.has_dots { TabLeader::Dots } else { TabLeader::None };
    Some(TabStop { position: Length::points(stop.place.into()), kind, leader })
}
