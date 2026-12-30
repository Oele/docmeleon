//! What a file says of its pages and lines: the format that each document begins with, and what changes it further on.

use docmeleon_core::{Length, Unit};
use docmeleon_text::{Page, Sides};

/// Lines are a sixth of an inch high, and there are ten columns to an inch.
pub(crate) const LINE: i64 = 12;

pub(crate) fn columns(count: i64) -> Length {
    Length::new(count, Unit::per_inch(10))
}

pub(crate) fn lines(count: i64) -> Length {
    Length::points(LINE * count)
}

/// The paper that nearly all documents are for, and how many lines go on it.
const LETTER: [Length; 2] = [Length::points(612), Length::points(792)];
const LETTER_LINES: i64 = 66;
/// A page with fewer lines than this is a sheet of its own, such as a label or an envelope.
const FEW_LINES: i64 = 58;
/// What no printer prints at each side.
const EDGE: Length = Length::points(18);
/// No page is longer or wider than 22 inches.
const MOST: Length = Length::points(1584);

/// The numbers that a code says, with spaces between them. The byte `ff` is a space that belongs to a word.
pub(crate) fn numbers(said: &[u8]) -> impl Iterator<Item = i64> {
    let words = said.split(|&byte| byte == b' ').filter(|word| !word.is_empty());
    words.map_while(|word| {
        std::str::from_utf8(word).ok()?.parse::<i64>().ok().filter(|number| number.abs() < 1_000_000)
    })
}

/// The last of the numbers that a code says. Most say what held before and then what holds from here on.
pub(crate) fn number(said: &[u8]) -> Option<i64> {
    numbers(said).last()
}

/// Where lines begin and end, and where tabs go to. Columns are counted from 1.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Ruler {
    pub(crate) left: i64,
    pub(crate) right: i64,
    /// Where each is, and whether it is at a decimal point.
    pub(crate) stops: Vec<(i64, bool)>,
}

impl Default for Ruler {
    fn default() -> Ruler {
        Ruler { left: 1, right: 65, stops: (6..=151).step_by(5).map(|column| (column, false)).collect() }
    }
}

impl Ruler {
    /// Reads one. The old ruler is there first, and then the new one.
    pub(crate) fn new(said: &[u8]) -> Option<Ruler> {
        let said = said.get(said.len() / 2..)?;
        let (pairs, _) = said.as_chunks::<2>();
        let (&[left, right], stops) = pairs.split_first()?;
        if left == 0 || left == 0xff || right <= left {
            return None;
        }
        let stops = stops.iter().filter(|stop| **stop != [0xff; 2]);
        let mut stops: Vec<_> = stops.map(|&[kind, column]| (i64::from(column), kind == 2)).collect();
        stops.sort_unstable();
        stops.dedup_by_key(|stop| stop.0);
        Some(Ruler { left: left.into(), right: right.into(), stops })
    }

    /// The tab stop behind a column.
    pub(crate) fn next(&self, column: i64) -> Option<(i64, bool)> {
        self.stops.iter().copied().find(|stop| stop.0 > column)
    }
}

/// The pages, in lines and columns.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Sheet {
    pub(crate) length: i64,
    pub(crate) top: i64,
    pub(crate) bottom: i64,
    /// How many columns are free before the first one.
    pub(crate) offset: i64,
}

impl Default for Sheet {
    fn default() -> Sheet {
        Sheet { length: LETTER_LINES, top: 6, bottom: 6, offset: 10 }
    }
}

/// How high a header or a footer is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Band {
    #[default]
    None,
    /// In the margin: the footer that says the number of the page if a document has none of its own.
    InMargin(i64),
    /// So many lines that the text does not have.
    InText(i64),
}

impl Sheet {
    /// The page, for text between two columns.
    pub(crate) fn page(&self, ruler: &Ruler, header: Band, footer: Band) -> Page {
        let is_letter = (FEW_LINES..=LETTER_LINES).contains(&self.length);
        let height = if is_letter { LETTER[1] } else { lines(self.length.clamp(3, 132)) };
        // A laser printer leaves some lines free by itself, and the document does not count them.
        let unseen = if is_letter { lines(LETTER_LINES - self.length).scaled(1, 2) } else { Length::ZERO };
        // Letters can be a trifle wider than they should: a full line has to fit all the same.
        let text = columns(ruler.right - ruler.left + 1) + Length::points(1);
        let start = columns(self.offset.clamp(0, 100) + ruler.left - 1).max(EDGE);
        let width = LETTER[0].max(start + text + EDGE).min(MOST);
        let half = (height.scaled(1, 2) - Length::points(LINE)).max(Length::ZERO);
        let side = |free: i64, band: Band| {
            let edge = unseen + lines(free.clamp(0, 66));
            let (margin, band) = match band {
                Band::None => (edge, edge.scaled(1, 2)),
                Band::InMargin(count) => (edge, lines((free - count).clamp(0, 66)).scaled(1, 2)),
                Band::InText(count) => (edge + lines(count), edge),
            };
            (margin.min(half), band.min(half))
        };
        let ((top, header), (bottom, footer)) = (side(self.top, header), side(self.bottom, footer));
        let left = start.min(width.scaled(1, 2));
        let right = (width - left - text).max(EDGE).min(width.scaled(1, 3));
        Page {
            width,
            height,
            margins: Sides { top, right, bottom, left },
            gutter: Length::ZERO,
            header,
            footer,
        }
    }
}
