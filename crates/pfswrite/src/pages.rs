//! How the pages are.

use docmeleon_core::{Length, Unit};
use docmeleon_text::{Page, Sides};

use crate::lines::Ruler;

/// A line is a sixth of an inch high, and a letter a tenth of one wide.
pub(crate) const LINE: i64 = 12;

pub(crate) fn columns(count: i64) -> Length {
    Length::new(count, Unit::per_inch(10))
}

fn lines(count: i64) -> Length {
    Length::points(LINE * count)
}

/// The paper of the country of the program, how many columns go on it, and how many lines.
const LETTER: [Length; 2] = [Length::points(612), Length::points(792)];
const LETTER_LINES: i64 = 66;
/// A page with fewer lines than this is a sheet of its own, such as a label.
const FEW_LINES: i64 = 50;
/// What no printer prints at each side.
pub(crate) const EDGE: Length = Length::points(18);
/// No page is longer or wider than 22 inches.
const MOST: Length = Length::points(1584);
const MOST_LINES: u16 = 132;

/// What a file says of its pages, in lines.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Sheet {
    length: i64,
    top: i64,
    bottom: i64,
}

impl Sheet {
    pub(crate) fn new([length, top, bottom]: [u16; 3]) -> Sheet {
        // First Choice has a number that no paper has for text without pages.
        if !(6..=MOST_LINES).contains(&length) || top.saturating_add(bottom) >= length {
            return Sheet { length: LETTER_LINES, top: 6, bottom: 6 };
        }
        Sheet { length: length.into(), top: top.into(), bottom: bottom.into() }
    }

    /// The page, for text between two columns, and with so many lines in the header and in the footer.
    pub(crate) fn page(&self, ruler: Ruler, bands: [usize; 2]) -> Page {
        let height = match self.length {
            FEW_LINES..=LETTER_LINES => LETTER[1],
            few => lines(few).min(MOST),
        };
        let start = columns(ruler.left.into()).max(EDGE);
        // Letters can be a trifle wider than they should: a full line has to fit all the same.
        let text = columns(i64::from(ruler.right - ruler.left)) + Length::points(1);
        let width = LETTER[0].max(start + text + EDGE).min(MOST);
        // The program puts them in the middle of the margin.
        let from_edge = |margin: i64, band: usize| {
            let free = lines((margin - i64::try_from(band).unwrap_or(margin)).max(0));
            free.scaled(1, 2)
        };
        let half = height.scaled(1, 2) - Length::points(LINE);
        let below = height - lines(self.length).min(height);
        let margins = Sides {
            top: lines(self.top).min(half),
            bottom: (below + lines(self.bottom)).min(half),
            left: start.min(width.scaled(1, 2)),
            right: (width - start - text).max(EDGE).min(width.scaled(1, 3)),
        };
        Page {
            width,
            height,
            margins,
            header: from_edge(self.top, bands[0]),
            footer: below + from_edge(self.bottom, bands[1]),
            ..Page::default()
        }
    }
}
