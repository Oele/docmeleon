//! Pages: sections with their margins and columns, and which letters stand on which page.

use docmeleon_core::{Budget, Error, Length};
use docmeleon_text::{Column, Columns, Page, Sides};

use crate::blocks::{Chunks, elements};
use crate::file::{File, long, word};
use crate::looks::eighths;
use crate::old::Old;

/// In the block where the document begins: the blocks with the elements that all its texts share, and further on its page.
const MAP: usize = 16;
/// The handles of the first text and of the list of its parts, in their block.
pub(crate) const TEXT: u16 = 0x1e;
const PARTS: u16 = 0x20;

/// The least room that the program keeps between a header and the edge of the paper.
const EDGE: Length = Length::points(18);

/// How long what is said of a section is before its name.
pub(crate) const SHEET: usize = 60;

/// Which block has the elements for what.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Map {
    pub(crate) chars: u16,
    pub(crate) paras: u16,
    pub(crate) graphics: u16,
    pub(crate) links: u16,
    pub(crate) styles: u16,
    /// The block with what stands beside the text.
    pub(crate) objects: u16,
    /// In points.
    pub(crate) width: u16,
    pub(crate) height: u16,
    /// The day and the time of the last change.
    pub(crate) changed: [u16; 2],
}

/// A section as the file has it.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Sheet<'a>(pub(crate) &'a [u8]);

/// Some letters of the text, and where they stand.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Part {
    /// Up to where in the text.
    pub(crate) end: usize,
    pub(crate) section: u16,
    /// Which page, from 0 on.
    pub(crate) page: i64,
    /// Where its first letter is in the text.
    start: usize,
    /// Where the column that they fill begins and ends, from the left edge of the paper.
    column: [Length; 2],
}

impl Map {
    /// Only how large the pages are, in points.
    pub(crate) fn of_page(width: u16, height: u16) -> Map {
        Map { width, height, ..Map::default() }
    }
}

impl Part {
    /// The letters of the only section that stand in a column of a page.
    pub(crate) fn new([start, end]: [usize; 2], page: usize, column: [Length; 2]) -> Part {
        Part { start, end, section: 0, page: page as i64, column }
    }
}

/// Up to so much, places are taken for the same.
const NEARLY: Length = Length::points(3);

fn is_near(a: Length, b: Length) -> bool {
    a <= b + NEARLY && b <= a + NEARLY
}

pub(crate) struct Pages<'a> {
    pub(crate) map: Map,
    pub(crate) sheets: Vec<Sheet<'a>>,
    /// The block with the text itself.
    pub(crate) text: u16,
    pub(crate) parts: Vec<Part>,
}

impl<'a> Pages<'a> {
    /// None if the file does not have what each document has.
    pub(crate) fn of(file: &File<'a>, budget: &mut Budget) -> Result<Option<Pages<'a>>, Error> {
        let Some(chunks) = Chunks::of(file, file.map()) else { return Ok(None) };
        let own = |n: usize| word(chunks.block, MAP + 2 * n);
        let map = Map {
            chars: own(0),
            paras: own(1),
            graphics: own(2),
            links: own(3),
            styles: own(5),
            objects: own(9),
            width: own(12),
            height: own(13),
            changed: [own(26), own(27)],
        };
        let first = chunks.first();
        let sheets = elements(chunks.get(first), budget)?.into_iter().map(Sheet).collect();
        let texts = elements(chunks.get(first.saturating_add(2)), budget)?;
        let Some(&text) = texts.first() else { return Ok(None) };
        let text = word(text, 3);
        let Some(chunks) = Chunks::of(file, text) else { return Ok(None) };
        let height = i64::from(map.height.max(1));
        let mut end = 0_usize;
        let parts = elements(chunks.get(PARTS), budget)?.into_iter().map(|part| {
            let start = end;
            end = start.saturating_add(long(part, 0) as usize);
            let top = i64::from(long(part, 14).cast_signed());
            let left = Length::points(long(part, 10).cast_signed().into());
            let column = [left, left + Length::points(word(part, 18).into())];
            Part { start, end, section: word(part, 8), page: top.max(0) / height, column }
        });
        Ok(Some(Pages { map, sheets, text, parts: parts.collect() }))
    }

    /// Those of a document from before version 2.
    pub(crate) fn of_old(old: &'a Old) -> Pages<'a> {
        Pages { map: old.map, sheets: vec![Sheet(&old.sheet)], text: 0, parts: old.parts.clone() }
    }

    /// The section that a letter stands in, or this one if the file does not say it.
    pub(crate) fn section(&self, at: usize, otherwise: usize) -> usize {
        let part = self.parts.get(self.parts.partition_point(|part| part.end <= at));
        let section = part.map(|part| usize::from(part.section)).filter(|&n| n < self.sheets.len());
        section.unwrap_or(otherwise)
    }

    /// Whether the letter at a place and the one before it stand on one page.
    pub(crate) fn is_on_page_of_last(&self, at: usize) -> bool {
        let page =
            |at| self.parts.get(self.parts.partition_point(|part| part.end <= at)).map(|part| part.page);
        page(at) == page(at.saturating_sub(1))
    }

    /// Puts the margins and the columns of a section where its text really stood, if that is not what the section says: a user
    /// can move and stretch each column of each page. Nothing is done if its pages are not like each other. True if the columns
    /// were put anywhere on the page, so that there is only one now.
    pub(crate) fn stretch(&self, section: usize, page: &mut Page, columns: &mut Columns) -> bool {
        let count = usize::from(columns.count);
        let width = |part: &Part| part.column[1] - part.column[0];
        let is_row = |parts: &[&Part]| parts.is_sorted_by(|a, b| a.column[1] <= b.column[0] + NEARLY);
        let own = self.parts.iter().filter(|part| usize::from(part.section) == section);
        let own: Vec<&Part> = own.filter(|part| width(part) > Length::ZERO).collect();
        let pages = || own.chunk_by(|a, b| a.page == b.page);
        let ends = |parts: &[&Part]| {
            let left = parts.iter().map(|part| part.column[0]).min()?;
            let right = parts.iter().map(|part| part.column[1]).max()?;
            (left >= Length::ZERO && right <= page.width).then_some([left, right])
        };
        let gaps = columns.gap.scaled(i64::from(columns.count) - 1, 1);
        let usual =
            (page.width - page.margins.left - page.margins.right - gaps).scaled(1, columns.count.into());

        if count > 1 && !pages().any(is_row) {
            let letters = |part: &&Part| part.end - part.start;
            let wide = own.iter().filter(|part| width(part) > usual.scaled(3, 2)).map(letters);
            let most = own.iter().map(letters).fold(0, usize::saturating_add) / 2;
            if wide.fold(0, usize::saturating_add) <= most {
                return false;
            }
            let Some([left, right]) = ends(&own) else { return false };
            (page.margins.left, page.margins.right) = (left, page.width - right);
            *columns = Columns::default();
            return true;
        }

        // The last page can have fewer columns.
        let mut full = pages().filter(|page| page.len() >= count);
        let Some(first) = full.next().filter(|first| first.len() == count && is_row(first)) else {
            return false;
        };
        let is_like = |a: &Part, b: &Part| (0..2).all(|n| is_near(a.column[n], b.column[n]));
        let are_like = |other: &[&Part]| {
            other.len() == count && first.iter().zip(other).all(|(part, other)| is_like(part, other))
        };
        let Some([left, right]) = ends(first).filter(|_| full.all(are_like)) else { return false };
        // On a page that is made of boxes, the text itself can be put away in a corner.
        if right - left < (page.width - page.margins.left - page.margins.right).scaled(1, 3) {
            return false;
        }
        let widths = || first.iter().map(|part| width(part));
        if !is_near(left, page.margins.left) || !is_near(right, page.width - page.margins.right) {
            (page.margins.left, page.margins.right) = (left, page.width - right);
        } else if widths().all(|width| is_near(width, usual)) {
            return false;
        }
        let gaps = || first.windows(2).map(|two| (two[1].column[0] - two[0].column[1]).max(Length::ZERO));
        let (Some(gap), Some(width)) = (gaps().next(), widths().next()) else { return false };
        columns.gap = gap;
        if !widths().all(|other| is_near(width, other)) || !gaps().all(|other| is_near(gap, other)) {
            let gaps = gaps().chain([Length::ZERO]);
            columns.uneven = widths().zip(gaps).map(|(width, gap)| Column { width, gap }).collect();
        }
        false
    }
}

impl Sheet<'_> {
    /// The number of its first page, if it does not go on from the section before.
    pub(crate) fn first_page(self) -> Option<u32> {
        (word(self.0, 3) & 0x8000 == 0).then(|| word(self.0, 5).into())
    }

    /// The blocks of its master pages: one, or one for each second page.
    pub(crate) fn masters(self) -> [Option<u16>; 2] {
        let master = |n: usize| Some(word(self.0, 23 + 2 * n)).filter(|&block| block != 0);
        [master(0), if word(self.0, 7) > 1 { master(1) } else { None }]
    }

    /// How many pages it had.
    pub(crate) fn pages(self) -> u32 {
        word(self.0, 42).into()
    }

    pub(crate) fn columns(self) -> Columns {
        let line = word(self.0, 11) > 0;
        Columns { count: word(self.0, 9).clamp(1, 100), gap: eighths(self.0, 13), line, ..Columns::default() }
    }

    pub(crate) fn page(self, map: &Map) -> Page {
        let side = |at: usize| eighths(self.0, at);
        let or = |points: u16, usual: Length| if points > 0 { Length::points(points.into()) } else { usual };
        let usual = Page::default();
        let margins = Sides { left: side(15), top: side(17), right: side(19), bottom: side(21) };
        Page {
            width: or(map.width, usual.width),
            height: or(map.height, usual.height),
            margins,
            gutter: Length::ZERO,
            header: EDGE.min(margins.top),
            footer: EDGE.min(margins.bottom),
        }
    }
}
