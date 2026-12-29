//! How the pages are.

use docmeleon_core::{Length, Unit};
use docmeleon_text::{Page, Sides};

use crate::file::Command;

/// A line is a sixth of an inch high, and a usual letter a tenth of one wide.
pub(crate) const LINE: i64 = 12;

pub(crate) fn columns(count: i64) -> Length {
    Length::new(count, Unit::per_inch(10))
}

fn lines(count: i64) -> Length {
    Length::points(LINE * count)
}

const MILLIMETRE: i64 = Length::PER_INCH * 10 / 254;
/// The paper of the country and the time, and how many whole lines go on it.
const A4: [Length; 2] = [Length::from_smallest(210 * MILLIMETRE), Length::from_smallest(297 * MILLIMETRE)];
const A4_LINES: i64 = 70;
/// The sheets of paper that hangs together.
const FANFOLD: i64 = 72;
/// What no printer prints at each side.
pub(crate) const EDGE: Length = Length::points(18);
/// No page is longer or wider than 22 inches.
const MOST: Length = Length::points(1584);
/// No number of a file is larger than this.
const MOST_LINES: u32 = 200;

/// What a file says of its pages, in lines and columns.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Sheet {
    pub(crate) length: u32,
    pub(crate) top: u32,
    pub(crate) bottom: u32,
    pub(crate) head_margin: Option<u32>,
    pub(crate) foot_margin: Option<u32>,
    pub(crate) offset: u32,
}

impl Default for Sheet {
    fn default() -> Sheet {
        Sheet { length: 60, top: 3, bottom: 3, head_margin: None, foot_margin: None, offset: 5 }
    }
}

impl Sheet {
    /// Takes what a command says of pages. `false` if it says something else.
    pub(crate) fn take(&mut self, command: Command<'_>) -> bool {
        let set = |to: &mut u32, number: Option<u32>| *to = number.unwrap_or(*to);
        match command {
            Command::Length(lines) => set(&mut self.length, lines),
            Command::Top(lines) => set(&mut self.top, lines),
            Command::Bottom(lines) => set(&mut self.bottom, lines),
            Command::HeadMargin(lines) => self.head_margin = lines,
            Command::FootMargin(lines) => self.foot_margin = lines,
            Command::Offset(columns) => set(&mut self.offset, columns),
            _ => return false,
        }
        true
    }

    /// How many lines of text go on a page.
    pub(crate) fn room(&self) -> u32 {
        self.length.saturating_sub(self.top.saturating_add(self.bottom)).max(1)
    }

    /// The page, for text between two columns, and with so many lines in the header and in the footer.
    pub(crate) fn page(&self, left: u32, right: u32, bands: [usize; 2]) -> Page {
        let small = |count: u32| i64::from(count.min(MOST_LINES));
        let length = small(self.length.max(10));
        let (height, all) = if length <= A4_LINES {
            (A4[1], A4_LINES)
        } else {
            let all = length.max(FANFOLD);
            (lines(all).min(MOST), all)
        };
        // The page of the program is in the middle of the paper.
        let around = lines(all - length).scaled(1, 2);
        let below = height - lines(length) - around;
        let [top, bottom] = [self.top, self.bottom].map(small);
        // The header and the footer are in the margins, with a line between them and the text if there is room.
        let from_edge = |margin: i64, away: Option<u32>, band: usize| {
            let free = (margin - i64::try_from(band).unwrap_or(margin)).max(0);
            lines(free - away.map_or(1, small).min(free))
        };
        let start = columns(small(self.offset) + small(left)).max(EDGE);
        // Letters can be a trifle wider than they should: a full line has to fit all the same.
        let text = columns(small(right).max(small(left) + 10) - small(left)) + Length::points(1);
        let width = A4[0].max(start + text + EDGE).min(MOST);
        // Large letters take a little more room than the program counts. This is less than a line, so not more lines go on a page.
        let spare = Length::points(LINE - 1).min(lines((bottom - bands[1] as i64).max(0)));
        let half = height.scaled(1, 2) - Length::points(LINE);
        let margins = Sides {
            top: (around + lines(top)).min(half),
            bottom: (below + lines(bottom) - spare).min(half),
            left: start.min(width.scaled(1, 2)),
            right: (width - start - text).max(EDGE).min(width.scaled(1, 4)),
        };
        Page {
            width,
            height,
            margins,
            header: around + from_edge(top, self.head_margin, bands[0]),
            footer: below + from_edge(bottom, self.foot_margin, bands[1]),
            ..Page::default()
        }
    }
}
