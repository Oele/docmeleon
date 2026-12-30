//! How the pages are.

use docmeleon_core::Length;
use docmeleon_text::{Columns, Page, Sides};

use crate::file::{tenths, word};

/// No page is longer or wider than 22 inches.
const MOST: u16 = 22 * 720;
/// No page is smaller than an inch.
const LEAST: u16 = 720;

/// What a part of a document has within its pages, in tenths of a point.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Zone {
    top: u16,
    bottom: u16,
    pub(crate) left: u16,
    right: u16,
    /// The room below the top and above the bottom where no text goes, for headers and footers.
    header: u16,
    footer: u16,
    columns: u16,
    gap: u16,
    /// The number of its first page.
    pub(crate) first: u16,
}

impl Default for Zone {
    fn default() -> Zone {
        let inch = 720;
        Zone {
            top: inch,
            bottom: inch,
            left: inch,
            right: inch,
            header: 0,
            footer: 0,
            columns: 1,
            gap: 135,
            first: 1,
        }
    }
}

impl Zone {
    /// From a chunk `PAGE`, which has two bytes more in the middle.
    pub(crate) fn of_page(data: &[u8]) -> Zone {
        let data = data.get(14..).unwrap_or_default();
        let start = data.get(..12).unwrap_or(data);
        Zone::of(&[start, data.get(14..).unwrap_or_default()].concat())
    }

    /// From the bytes that say it, in a chunk `SEC1` or `SHD1`.
    pub(crate) fn of(data: &[u8]) -> Zone {
        let of = |at: usize| word(data, 2 * at).min(MOST / 2);
        let [top, bottom, left, right, header, footer] = [0, 1, 2, 3, 4, 5].map(of);
        Zone {
            top,
            bottom,
            left,
            right,
            header,
            footer,
            columns: of(6).clamp(1, 9),
            gap: of(7),
            first: word(data, 16),
        }
    }
}

/// The paper.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Sheet {
    width: u16,
    height: u16,
}

impl Default for Sheet {
    fn default() -> Sheet {
        Sheet { width: 6120, height: 7920 }
    }
}

impl Sheet {
    /// From a chunk `PAGE` or `PAG3`, which begin alike.
    pub(crate) fn of(data: &[u8]) -> Sheet {
        let size =
            |at: usize, usual: u16| Some(word(data, at)).filter(|&size| size >= LEAST).unwrap_or(usual);
        let usual = Sheet::default();
        Sheet { width: size(2, usual.width).min(MOST), height: size(4, usual.height).min(MOST) }
    }

    /// The pages of a part of the document.
    pub(crate) fn page(&self, zone: &Zone) -> Page {
        let part = |margin: u16, of: u16, share: u16| tenths(margin.min(of / share));
        Page {
            width: tenths(self.width),
            height: tenths(self.height),
            margins: Sides {
                top: part(zone.top.saturating_add(zone.header), self.height, 2),
                bottom: part(zone.bottom.saturating_add(zone.footer), self.height, 3),
                left: part(zone.left, self.width, 2),
                right: part(zone.right, self.width, 3),
            },
            gutter: Length::ZERO,
            // A master page has its text between the margins, beside the room that it leaves for this text.
            header: part(zone.top, self.height, 3),
            footer: part(zone.bottom, self.height, 3),
        }
    }

    pub(crate) fn columns(zone: &Zone) -> Columns {
        Columns { count: zone.columns, gap: tenths(zone.gap), ..Columns::default() }
    }
}
