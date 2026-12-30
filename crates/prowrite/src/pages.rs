//! How the pages are.

use docmeleon_core::Length;
use docmeleon_text::{Columns, NumberKind, Page, Sides};

use crate::file::{byte, tenths, word};

/// No page is longer or wider than 22 inches.
const MOST: u16 = 22 * 720;

/// What a file says of its pages, in tenths of a point.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Sheet {
    width: u16,
    height: u16,
    top: u16,
    bottom: u16,
    /// What is free at the sides of the paper. Paragraphs are measured from there.
    left: u16,
    right: u16,
    gutter: u16,
    columns: u8,
    gap: u16,
    /// The number of the first page.
    pub(crate) first: u16,
    style: u8,
}

impl Default for Sheet {
    /// What the first version has, which does not say it.
    fn default() -> Sheet {
        Sheet {
            width: 6120,
            height: 7920,
            top: 360,
            bottom: 360,
            left: 180,
            right: 180,
            gutter: 0,
            columns: 1,
            gap: 90,
            first: 1,
            style: 0,
        }
    }
}

impl Sheet {
    /// Takes a chunk `PSET`: how large the paper is.
    pub(crate) fn set_paper(&mut self, data: &[u8]) {
        let of = |high: usize| Some(word(data, high + 2)).filter(|&size| word(data, high) == 0 && size > 720);
        self.width = of(2).unwrap_or(self.width).min(MOST);
        self.height = of(6).unwrap_or(self.height).min(MOST);
    }

    /// Takes a chunk `DOC `: the number of the first page, and how numbers look.
    pub(crate) fn set_numbers(&mut self, data: &[u8]) {
        (self.first, self.style) = (word(data, 0), byte(data, 2));
    }

    /// Takes a chunk `SECT`, which later versions have beside that.
    pub(crate) fn set_section(&mut self, data: &[u8]) {
        if data.len() < 20 {
            return;
        }
        let of = |at: usize| word(data, at).min(MOST / 4);
        self.set_numbers(data);
        self.columns = byte(data, 6).clamp(1, 9);
        [self.top, self.bottom, self.left, self.right] = [8, 10, 12, 14].map(of);
        (self.gutter, self.gap) = (of(16), of(18));
    }

    /// Whether pages are bound: the room for that is at the inner side.
    pub(crate) fn has_gutter(&self) -> bool {
        self.gutter > 0
    }

    pub(crate) fn numbers(&self) -> NumberKind {
        match self.style {
            1 => NumberKind::UpperRoman,
            2 => NumberKind::LowerRoman,
            3 => NumberKind::UpperLetter,
            4 => NumberKind::LowerLetter,
            _ => NumberKind::Decimal,
        }
    }

    pub(crate) fn columns(&self) -> Columns {
        Columns { count: self.columns.into(), gap: tenths(self.gap), ..Columns::default() }
    }

    /// How far from the sides of the pages paragraphs can be at most: at least an inch is left for text.
    pub(crate) fn most_margin(&self) -> u16 {
        (self.width.saturating_sub(self.left + self.right + 720)) / 2
    }

    /// The page, for text that is so far from the sides. The header and the footer are at the margin, and the text makes room for them.
    pub(crate) fn page(&self, left: u16, right: u16) -> Page {
        let half = |margin: u16, of: u16| -> Length { tenths(margin.min(of / 3)) };
        let [top, bottom] = [self.top, self.bottom].map(|margin| half(margin, self.height));
        Page {
            width: tenths(self.width),
            height: tenths(self.height),
            margins: Sides {
                top,
                bottom,
                left: tenths(self.left) + tenths(left),
                right: tenths(self.right) + tenths(right),
            },
            gutter: half(self.gutter, self.width),
            header: top,
            footer: bottom,
        }
    }
}
