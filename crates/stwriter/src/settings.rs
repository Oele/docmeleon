//! What the commands of a text come to: lines, columns and pages.

use docmeleon_core::{Length, Unit};
use docmeleon_text::{Column, Columns, LineSpacing, Page, Sides};

use crate::file::Setting;

/// How wide the paper is. The file does not say it; the manual takes margins of ten letters at both sides of a line of 65 for an inch.
pub(crate) const PAPER: Length = Length::points(612);
/// The sizes of the paper in half lines: that of a new document, and that of A4, of which the width is another one.
const LETTER: i32 = 132;
const A4: i32 = 140;
const A4_WIDTH: Length = Length::twips(11_906);
/// What no printer reaches at the edge of the paper.
pub(crate) const EDGE: Length = Length::points(18);
/// Letters of Courier New are a little wider than three fifths of their size, and slanted ones lean over. This is more than that makes
/// of any line, and less than a letter.
const SLACK: Length = Length::points(2);

/// How wide letters are: the half of the look that lines and columns are measured with.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub(crate) struct Pitch {
    is_condensed: bool,
    is_elite: bool,
}

impl Pitch {
    /// The size of Courier that is as wide: for 10, 12, 17 and 20 letters to an inch.
    pub(crate) fn size(self) -> Length {
        Length::points(match (self.is_condensed, self.is_elite) {
            (false, false) => 12,
            (false, true) => 10,
            (true, false) => 7,
            (true, true) => 6,
        })
    }

    /// How wide so many letters are.
    pub(crate) fn letters(self, count: i32) -> Length {
        self.size().scaled(3 * i64::from(count), 5)
    }
}

/// So many half lines.
pub(crate) fn half_lines(count: i32) -> Length {
    Length::new(count.into(), Unit::per_inch(12))
}

/// All that commands with a number have set at a place in the text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Settings {
    pub(crate) left: i32,
    pub(crate) right: i32,
    second_left: i32,
    second_right: i32,
    top: i32,
    bottom: i32,
    length: i32,
    pub(crate) spacing: i32,
    between: i32,
    pub(crate) indent: i32,
    pub(crate) is_justified: bool,
    pub(crate) style: i32,
}

impl Default for Settings {
    /// What a new document has.
    fn default() -> Settings {
        Settings {
            left: 10,
            right: 70,
            second_left: 0,
            second_right: 0,
            top: 12,
            bottom: 12,
            length: LETTER,
            spacing: 2,
            between: 4,
            indent: 5,
            is_justified: false,
            style: 0,
        }
    }
}

impl Settings {
    /// What a command does. Without a number it only sets the style: to 0.
    pub(crate) fn set(&mut self, setting: Setting, number: Option<i32>) {
        /// More than any printer has, across and down.
        const WIDEST: i32 = 250;
        const LONGEST: i32 = 264;
        let Some(number) = number.or((setting == Setting::Style).then_some(0)) else { return };
        let across = number.clamp(0, WIDEST);
        // The program takes the next even number.
        let down = (number.clamp(0, LONGEST) + 1) / 2 * 2;
        match setting {
            Setting::Left => self.left = across,
            Setting::Right => self.right = across,
            Setting::SecondLeft => self.second_left = across,
            Setting::SecondRight => self.second_right = across,
            Setting::Top => self.top = down,
            Setting::Bottom => self.bottom = down,
            Setting::Length => self.length = down,
            Setting::Spacing => self.spacing = down.clamp(2, 48),
            Setting::Between => self.between = down.min(96),
            Setting::Indent => self.indent = number.clamp(-WIDEST, WIDEST),
            Setting::Justify => self.is_justified = number != 0,
            Setting::Style => self.style = number & 15,
        }
    }

    pub(crate) fn pitch(&self) -> Pitch {
        Pitch { is_condensed: self.style & 2 != 0, is_elite: self.style & 8 != 0 }
    }

    /// Where lines end: filled ones a letter further. If that is not behind where they begin, they are as long as those of a new
    /// document.
    pub(crate) fn right(&self) -> i32 {
        (if self.right > self.left { self.right } else { self.left + 60 }) + i32::from(self.is_justified)
    }

    /// Where those of the second column end.
    fn second_right(&self) -> i32 {
        self.second_right + i32::from(self.is_justified)
    }

    /// How many letters a line has room for.
    pub(crate) fn width(&self) -> i32 {
        self.right() - self.left
    }

    /// The room above a paragraph beyond that of its lines, in half lines.
    pub(crate) fn above(&self) -> i32 {
        (self.between - self.spacing).max(0)
    }

    /// Where the lines begin and end on the paper, or the same of both columns together.
    pub(crate) fn edges(&self, of_both: bool) -> Edges {
        if of_both && self.has_two_columns() {
            let right = self.pitch().letters(self.second_right());
            return Edges { right, ..self.edges_at(self.pitch()) };
        }
        self.edges_at(self.pitch())
    }

    /// Where lines of letters that wide begin and end.
    pub(crate) fn edges_at(&self, pitch: Pitch) -> Edges {
        Edges { left: pitch.letters(self.left), right: pitch.letters(self.right()) }
    }

    fn has_two_columns(&self) -> bool {
        self.second_left > self.left && self.second_right > self.second_left
    }

    pub(crate) fn sheet(&self) -> Sheet {
        let columns = self.has_two_columns().then(|| TwoColumns {
            left: self.left,
            right: self.right().min(self.second_left),
            second_left: self.second_left,
            second_right: self.second_right(),
            pitch: self.pitch(),
        });
        Sheet { top: self.top, bottom: self.bottom, length: self.length, columns }
    }
}

/// Where lines begin and end, from the left edge of the paper.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Edges {
    pub(crate) left: Length,
    pub(crate) right: Length,
}

/// The columns of a text that has two of them, in letters.
#[derive(Clone, Copy, Debug)]
pub(crate) struct TwoColumns {
    left: i32,
    right: i32,
    second_left: i32,
    second_right: i32,
    pitch: Pitch,
}

/// What a page is like. Lengths are in half lines.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Sheet {
    pub(crate) top: i32,
    pub(crate) bottom: i32,
    pub(crate) length: i32,
    pub(crate) columns: Option<TwoColumns>,
}

/// What does not change on a page: the lines and columns that it has by itself.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Usual {
    /// Where its lines begin and end.
    pub(crate) edges: Edges,
    pub(crate) pitch: Pitch,
    /// How high they are, in half lines.
    pub(crate) spacing: i32,
    /// How far the text needs the paper to go.
    pub(crate) widest: Length,
}

impl Sheet {
    /// Whether two pages have their columns in the same places. What the lines in them have may change.
    pub(crate) fn has_columns_of(&self, other: &Sheet) -> bool {
        self.columns.map(|columns| columns.second_left) == other.columns.map(|columns| columns.second_left)
    }

    /// Whether two pages are the same, but for their columns.
    pub(crate) fn has_paper_of(&self, other: &Sheet) -> bool {
        (self.top, self.bottom, self.length) == (other.top, other.bottom, other.length)
    }

    /// How many half lines of text there is room for, with lines this high: the program begins one more where the bottom margin
    /// begins.
    pub(crate) fn room(&self, spacing: i32) -> i32 {
        let on_page = (self.length - self.top - self.bottom + spacing).max(2);
        if self.columns.is_some() { 2 * on_page } else { on_page }
    }

    /// Whether the text goes on over the ends of pages.
    pub(crate) fn is_endless(&self) -> bool {
        self.top == 0 && self.bottom == 0 && self.length >= 120
    }

    /// The page and its columns, and the edges from which the lengths of its headers count.
    pub(crate) fn page(&self, usual: &Usual, footer_lines: usize) -> (Page, Edges, Columns) {
        /// Paper is not smaller than an inch.
        const LEAST: i32 = 12;
        let own = if self.length == A4 { A4_WIDTH } else { PAPER };
        let width = if usual.widest + EDGE > own { usual.widest + EDGE + EDGE } else { own };
        let length = if self.length < LEAST { LETTER } else { self.length };
        // One line more than the bottom margin leaves room for.
        let (top, bottom) =
            if self.is_endless() { (12, 12) } else { (self.top, self.bottom - usual.spacing) };
        let bottom = bottom.max(0);
        let (top, bottom) = if top + bottom > length - LEAST / 2 { (0, 0) } else { (top, bottom) };
        let (edges, columns) = match &self.columns {
            None => (usual.edges, Columns::default()),
            Some(columns) => columns.on_page(),
        };
        // Lines that begin at the very edge of the paper stood a little further in: printers have an edge there.
        let shift = (EDGE - edges.left).max(Length::ZERO).min((width - EDGE - edges.right).max(Length::ZERO));
        let right = (width - edges.right - shift - SLACK).max(Length::ZERO);
        let page = Page {
            width,
            height: half_lines(length),
            margins: Sides {
                top: half_lines(top),
                bottom: half_lines(bottom),
                left: edges.left + shift,
                right,
            },
            header: half_lines(2),
            // There is room for two lines above the last one of the page. One alone is the first of them.
            footer: half_lines(if footer_lines == 1 { 4 } else { 2 }),
            ..Page::default()
        };
        (page, edges, columns)
    }
}

impl TwoColumns {
    /// Where the lines of the first one are.
    pub(crate) fn first(&self) -> Edges {
        Edges { left: self.pitch.letters(self.left), right: self.pitch.letters(self.right) }
    }

    fn on_page(&self) -> (Edges, Columns) {
        let Edges { left, right } = self.first();
        let [second_left, second_right] =
            [self.second_left, self.second_right].map(|at| self.pitch.letters(at));
        let gap = (second_left - right - SLACK).max(Length::ZERO);
        let widths = [right - left + SLACK, second_right - second_left + SLACK];
        let uneven = if widths[0] == widths[1] {
            Vec::new()
        } else {
            vec![Column { width: widths[0], gap }, Column { width: widths[1], gap: Length::ZERO }]
        };
        (Edges { left, right: second_right }, Columns { count: 2, gap, line: false, uneven })
    }
}

/// From line to line.
pub(crate) fn line_spacing(half: i32) -> LineSpacing {
    LineSpacing::Exactly(half_lines(half))
}
