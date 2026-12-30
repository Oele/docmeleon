//! How the pages are.

use docmeleon_core::Length;
use docmeleon_text::{Columns, Page, Sides};

use crate::file::{Spot, byte, place, thousandths, word};

/// An inch.
const INCH: i64 = 72_000;
/// No page is longer or wider than 22 inches.
const MOST: i64 = 22 * INCH;

/// What a file says of its pages, in a chunk `WDOC`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Sheet {
    pub(crate) width: i64,
    pub(crate) height: i64,
    pub(crate) left: i64,
    pub(crate) right: i64,
    pub(crate) top: i64,
    pub(crate) bottom: i64,
    /// How far the header is from the top of the paper, and the footer from its bottom.
    header: i64,
    footer: i64,
    /// Whether pages have headers and footers.
    pub(crate) has_bands: bool,
    pub(crate) columns: u16,
    pub(crate) gap: i64,
    /// The number of the first page.
    pub(crate) first: u16,
}

impl Default for Sheet {
    fn default() -> Sheet {
        Sheet {
            width: 595_440,
            height: 843_336,
            left: INCH,
            right: INCH,
            top: INCH,
            bottom: INCH,
            header: INCH / 2,
            footer: INCH / 2,
            has_bands: true,
            columns: 1,
            gap: INCH / 4,
            first: 1,
        }
    }
}

impl Sheet {
    pub(crate) fn of(data: &[u8]) -> Sheet {
        let usual = Sheet::default();
        let paper = |at: usize, usual: i64| match place(data, at) {
            size if size > INCH => size.min(MOST),
            _ => usual,
        };
        let (width, height) = (paper(4, usual.width), paper(8, usual.height));
        // At least a quarter of the paper is left for text.
        let margin = |at: usize, size: i64| place(data, at).min(size * 3 / 8);
        let columns = byte(data, 39).clamp(1, 9);
        Sheet {
            width,
            height,
            left: margin(12, width),
            right: margin(16, width),
            top: margin(20, height),
            bottom: margin(24, height),
            header: margin(28, height),
            footer: margin(32, height),
            has_bands: byte(data, 36) != 0,
            columns: columns.into(),
            gap: place(data, 50).min(width / 4 / i64::from(columns)),
            first: word(data, 0),
        }
    }

    pub(crate) fn columns(&self) -> Columns {
        Columns { count: self.columns, gap: thousandths(self.gap), ..Columns::default() }
    }

    pub(crate) fn page(&self) -> Page {
        Page {
            width: thousandths(self.width),
            height: thousandths(self.height),
            margins: Sides {
                top: thousandths(self.top),
                bottom: thousandths(self.bottom),
                left: thousandths(self.left),
                right: thousandths(self.right),
            },
            gutter: Length::ZERO,
            header: thousandths(self.header),
            footer: thousandths(self.footer),
        }
    }

    /// How wide the text is, with all its columns.
    fn text_width(&self) -> i64 {
        self.width - self.left - self.right
    }

    /// How high a column is, and how wide.
    pub(crate) fn room(&self) -> (i64, i64) {
        let gaps = self.gap * i64::from(self.columns - 1);
        (self.height - self.top - self.bottom, (self.text_width() - gaps) / i64::from(self.columns))
    }

    /// In which column a place is, counted from 0.
    pub(crate) fn column(&self, across: i64) -> u16 {
        let step = self.room().1 + self.gap;
        let column = (across - self.left).max(0) / step.max(1);
        u16::try_from(column).unwrap_or(0).min(self.columns - 1)
    }

    /// For the text itself.
    pub(crate) fn frame(&self) -> Frame {
        Frame { left: self.left, right: self.right }
    }

    /// For the text of a box that goes on in the text of the page: it stays as far from the sides as it was, if that leaves room for it.
    pub(crate) fn frame_of(&self, spot: Spot) -> Frame {
        let left = (spot.left - self.left).max(0);
        let right = (self.width - self.right - spot.left - spot.width).max(0);
        let has_room = |left: i64, right: i64| self.text_width() - left - right >= INCH;
        match (left, right) {
            _ if self.columns > 1 => Frame::default(),
            (left, right) if has_room(left, right) => Frame { left: -left, right: -right },
            (left, _) if has_room(left, 0) => Frame { left: -left, right: 0 },
            _ => Frame::default(),
        }
    }
}

/// How far from where paragraphs are measured the text begins and ends.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Frame {
    pub(crate) left: i64,
    pub(crate) right: i64,
}
