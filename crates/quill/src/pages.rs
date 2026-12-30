//! How the pages are.

use docmeleon_core::{Length, Unit};
use docmeleon_text::{Page, Sides};

use crate::file::Layout;

/// A line is a sixth of an inch high, and a letter a tenth of one wide.
pub(crate) const LINE: i64 = 12;

pub(crate) fn columns(count: i64) -> Length {
    Length::new(count, Unit::per_inch(10))
}

fn lines(count: i64) -> Length {
    Length::points(LINE * count)
}

const MILLIMETRE: i64 = Length::PER_INCH * 10 / 254;
/// The paper that the program's manual speaks of, and how many whole lines go on it.
const A4: [Length; 2] = [Length::from_smallest(210 * MILLIMETRE), Length::from_smallest(297 * MILLIMETRE)];
const A4_LINES: i64 = 70;
/// What no printer prints at each side.
const EDGE: Length = Length::points(18);
/// No page is longer or wider than 22 inches.
const MOST: Length = Length::points(1584);

/// The columns of a text: its first one, the last one of the most lines, and the last one of all.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Edges {
    pub(crate) left: u8,
    pub(crate) right: u8,
    pub(crate) widest: u8,
}

/// The page, for a text with these edges.
pub(crate) fn page(layout: &Layout<'_>, edges: Edges, has_bands: [bool; 2]) -> Page {
    let length = i64::from(layout.length);
    // Without a length there are no pages: all is on one long sheet, which paper of today is not.
    let height = if length <= A4_LINES { A4[1] } else { lines(length).min(MOST) };
    let length = if length == 0 { A4_LINES } else { length.max(20) };
    let start = columns(edges.left.into()).max(EDGE);
    // Letters can be a trifle wider than they should: a full line has to fit all the same.
    let text = |right: u8| {
        columns(i64::from(right.max(edges.left.saturating_add(10))) + 1 - i64::from(edges.left))
            + Length::points(1)
    };
    let width = A4[0].max(start + text(edges.widest) + EDGE).min(MOST);
    let [top, bottom] = [layout.top, layout.bottom].map(i64::from);
    // The header is under the empty lines at the top, and the footer above those at the bottom.
    let band = |at: usize| if has_bands[at] { 1 + i64::from(layout.bands[at].room) } else { 0 };
    let below = (height - lines(length)).max(Length::ZERO);
    let half = height.scaled(1, 2) - lines(1);
    let margins = Sides {
        top: lines(top + band(0)).max(EDGE).min(half),
        // A little less than it says: letters may be a trifle higher too, and as many lines go on the page.
        bottom: (below + lines(bottom + band(1)) - Length::points(LINE / 2)).max(EDGE).min(half),
        left: start.min(width.scaled(1, 2)),
        right: (width - start - text(edges.right)).max(EDGE).min(width.scaled(1, 2) - Length::points(36)),
    };
    Page {
        width,
        height,
        margins,
        header: lines(top).min(half),
        footer: (below + lines(bottom)).min(half),
        ..Page::default()
    }
}
