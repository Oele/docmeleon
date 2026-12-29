//! What the options of a text come to: its paragraphs, its lines and its pages.

use docmeleon_core::{Length, Unit};
use docmeleon_text::{Alignment, LineSpacing, Page, ParaProps, Sides, TabKind, TabStop};

use crate::letters::Pitch;

/// The options for the pages, in tenths of an inch.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Paper {
    /// How far the printer goes from left to right. The margins count from there.
    pub(crate) platen: u8,
    pub(crate) height: u8,
    pub(crate) top: u8,
    pub(crate) bottom: u8,
}

/// What a line has.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct Lines {
    /// The margins, in tenths of an inch.
    pub(crate) left: u8,
    pub(crate) right: u8,
    pub(crate) pitch: Pitch,
    /// How many there are to an inch, and how many each takes.
    pub(crate) per_inch: u8,
    pub(crate) each: u8,
}

impl Default for Paper {
    fn default() -> Paper {
        Paper { platen: 80, height: 110, top: 0, bottom: 20 }
    }
}

impl Default for Lines {
    fn default() -> Lines {
        Lines { left: 10, right: 10, pitch: Pitch::USUAL, per_inch: 6, each: 1 }
    }
}

/// All options that hold at a place in a text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Options {
    pub(crate) paper: Paper,
    pub(crate) lines: Lines,
    pub(crate) alignment: Alignment,
    /// How many letters the lines of a paragraph after the first are further in.
    pub(crate) indent: u8,
    /// The tab stops, a letter for each place of the screen, of which the first is at the least margin.
    pub(crate) tabs: Vec<u8>,
    pub(crate) least_margin: u8,
}

pub(crate) fn tenths(count: i64) -> Length {
    Length::new(count, Unit::per_inch(10))
}

impl Lines {
    /// How high so many lines are.
    pub(crate) fn height(&self, count: usize) -> Length {
        let per_inch = if self.per_inch == 0 { 6 } else { self.per_inch };
        Length::new(count as i64 * i64::from(self.each), Unit::per_inch(per_inch.into()))
    }
}

impl Options {
    /// What a paragraph has if the text around it has these margins and that platen.
    pub(crate) fn paragraph(&self, around: &Lines, platen: u8) -> ParaProps {
        let Lines { left, right, .. } = self.lines;
        let beyond = |own: u8, other: u8| i64::from(own) - i64::from(other);
        // Lines that are centred or at the right have no indent.
        let hangs = matches!(self.alignment, Alignment::Left | Alignment::Justify);
        let indent = self.lines.pitch.letters(if hangs { self.indent.into() } else { 0 });
        ParaProps {
            alignment: Some(self.alignment),
            left: Some(tenths(beyond(left, around.left)) + indent),
            first_line: Some(Length::ZERO - indent),
            right: Some(tenths(beyond(right, around.right) + beyond(platen, self.paper.platen))),
            line_spacing: Some(LineSpacing::Exactly(self.lines.height(1))),
            ..ParaProps::default()
        }
    }

    /// The tab stops from the left edge of a text with this margin.
    pub(crate) fn stops(&self, left: u8) -> Vec<TabStop> {
        let start = tenths(i64::from(self.least_margin) - i64::from(left));
        let stop = |(place, kind): (usize, &u8)| {
            let (kind, letters) = match kind {
                b'<' | b'|' | b'!' => (TabKind::Left, place),
                b'^' => (TabKind::Center, place),
                // The last letter is in the place of the stop.
                b'>' => (TabKind::Right, place + 1),
                b'.' => (TabKind::Decimal, place),
                _ => return None,
            };
            let position = start + self.lines.pitch.letters(letters);
            (position > Length::ZERO).then_some(TabStop { position, kind, ..TabStop::default() })
        };
        self.tabs.iter().enumerate().filter_map(stop).collect()
    }
}

impl Paper {
    /// The page for texts with these margins.
    pub(crate) fn page(&self, lines: &Lines, above: Length, below: Length) -> Page {
        /// The paper is 8.5 inches wide, or as wide as the platen if that is more. No page is longer than 22 inches.
        const WIDTH: u8 = 85;
        const LONGEST: u8 = 220;
        /// A page has room for some text whatever the options say.
        const LEAST: u8 = 10;
        let width = self.platen.max(WIDTH);
        let height =
            if self.height == 0 { Paper::default().height } else { self.height.clamp(LEAST, LONGEST) };
        // A top margin of nothing is for whoever puts the paper in the printer where the text begins. The bottom margin has the room
        // of both then.
        let (top, bottom) = match self.top {
            0 => (self.bottom / 2, self.bottom - self.bottom / 2),
            top => (top, self.bottom),
        };
        let bottom = bottom.min((height - LEAST).saturating_sub(top));
        let top = top.min(height - LEAST);
        // The platen is in the middle of the paper.
        let aside = |margin: u8| tenths(margin.into()) + tenths((width - self.platen).into()).scaled(1, 2);
        let left = lines.left.min(self.platen.saturating_sub(LEAST));
        let right = lines.right.min(self.platen.saturating_sub(LEAST).saturating_sub(left));
        let [head, foot] = [top, bottom].map(|margin| tenths(margin.into()));
        let room = tenths((height - LEAST).into()) - head - foot;
        let (above, below) = if above + below > room { (Length::ZERO, Length::ZERO) } else { (above, below) };
        Page {
            width: tenths(width.into()),
            height: tenths(height.into()),
            margins: Sides {
                top: head + above,
                bottom: foot + below,
                left: aside(left),
                right: aside(right),
            },
            header: head,
            footer: foot,
            ..Page::default()
        }
    }
}
