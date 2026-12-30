//! The paper, and which pages there are.

use docmeleon_core::{Budget, Error, Length};
use docmeleon_text::{Column, Columns, Page, Sides};

use crate::file::{Blocks, UNICODE, length, short};
use crate::objects::{Object, Objects};

/// No page is smaller than this.
const LEAST: Length = Length::points(18);
/// None is larger: 200 inches.
const MOST: Length = Length::points(14_400);

/// How wide and high the paper is.
pub(crate) fn paper(blocks: &Blocks<'_>) -> Option<[Length; 2]> {
    let data = blocks.get(b"FRM ")?.data;
    // Two bytes, the name of the paper, its size, and more on labels of which there are many on a sheet. The last two bytes say whether
    // it lies on its side.
    let mut at = 2;
    short(data, &mut at)?;
    let side = |at: usize| length(blocks.order.long(data, at));
    let mut sides = [side(at), side(at + 4)];
    if data.len() >= at + 31 && blocks.order.word(data, data.len() - 2) == 1 {
        sides.reverse();
    }
    sides.iter().all(|side| (LEAST..=MOST).contains(side)).then_some(sides)
}

/// How the text stands on a page.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Sheet {
    pub(crate) page: Page,
    pub(crate) columns: Columns,
}

impl Sheet {
    /// From the paper and the frames that the text goes through. Those beside each other are columns.
    pub(crate) fn of(paper: Option<[Length; 2]>, frames: &[&Object<'_>]) -> Sheet {
        let mut page = Page::default();
        if let Some([width, height]) = paper {
            (page.width, page.height) = (width, height);
        }
        let mut sides: Vec<[Length; 2]> = frames
            .iter()
            .map(|frame| [frame.left, frame.right])
            .filter(|[left, right]| left < right)
            .collect();
        sides.sort();
        let mut columns: Vec<[Length; 2]> = Vec::new();
        for side in sides {
            match columns.last_mut() {
                Some(last) if side[0] < last[1] => last[1] = last[1].max(side[1]),
                _ => columns.push(side),
            }
        }
        let (Some(first), Some(last)) = (columns.first(), columns.last()) else {
            return Sheet { page, columns: Columns::default() };
        };
        let top = frames.iter().map(|frame| frame.top).min().unwrap_or(Length::ZERO);
        let bottom = frames.iter().map(|frame| frame.bottom).max().unwrap_or(page.height);
        // On paper with labels a frame may be larger than one of them.
        let part = |margin: Length, of: Length, share: i64| margin.max(Length::ZERO).min(of.scaled(1, share));
        page.margins = Sides {
            top: part(top, page.height, 2),
            bottom: part(page.height - bottom, page.height, 3),
            left: part(first[0], page.width, 2),
            right: part(page.width - last[1], page.width, 3),
        };
        Sheet { page, columns: columns_of(&columns) }
    }

    /// Whether its left margin is the right one of the other, and the other way round.
    pub(crate) fn is_mirror_of(&self, other: &Sheet) -> bool {
        let (own, margins) = (self.page.margins, other.page.margins);
        let near = |one: Length, two: Length| one - two < NEAR && two - one < NEAR;
        near(own.left, margins.right)
            && near(own.right, margins.left)
            && near(own.top, margins.top)
            && near(own.bottom, margins.bottom)
            && !near(own.left, own.right)
            && self.columns.count == other.columns.count
    }
}

/// What nobody sees.
const NEAR: Length = Length::points(3);

fn columns_of(sides: &[[Length; 2]]) -> Columns {
    let gaps: Vec<Length> = sides.windows(2).map(|pair| pair[1][0] - pair[0][1]).collect();
    let Some(&gap) = gaps.first() else { return Columns::default() };
    let width = |side: &[Length; 2]| side[1] - side[0];
    let near = |one: Length, two: Length| one - two < NEAR && two - one < NEAR;
    let is_even = gaps.iter().all(|&other| near(gap, other))
        && sides.iter().all(|side| near(width(side), width(&sides[0])));
    let mut all = Vec::new();
    if !is_even {
        let gaps = gaps.iter().copied().chain([Length::ZERO]);
        all.extend(sides.iter().zip(gaps).map(|(side, gap)| Column { width: width(side), gap }));
    }
    Columns { count: sides.len().min(45) as u16, gap, uneven: all, ..Columns::default() }
}

/// One page.
#[derive(Clone, Copy, Debug, Default)]
struct Entry {
    /// How many objects there are on it.
    objects: u32,
    /// The master pages that it has if its number is even, and if it is odd.
    left: u32,
    right: u32,
}

/// All pages, the master pages first.
#[derive(Clone, Debug, Default)]
pub(crate) struct Pages {
    sheets: Vec<Entry>,
    /// How many of them are master pages. They have the numbers from 1 on, and there is a page 0 that has nothing on it.
    pub(crate) masters: usize,
    /// What number the first page of the text has.
    pub(crate) first: i32,
}

impl Pages {
    /// What the file says of its pages.
    pub(crate) fn of(blocks: &Blocks<'_>, budget: &mut Budget) -> Result<Pages, Error> {
        let Some(sheets) = blocks.get(b"PAGS") else { return Ok(Pages { first: 1, ..Pages::default() }) };
        let data = sheets.data;
        let is_new = blocks.version >= UNICODE;
        // In old files both blocks are one.
        let numbers = if is_new { blocks.get(b"PAGN").map_or(&[][..], |block| block.data) } else { data };
        let first = if numbers.len() < 10 { 1 } else { blocks.order.long(numbers, 6) as i32 };
        let long = |at: usize| blocks.order.long(data, at);
        let word = |at: usize| u32::from(blocks.order.word(data, at));
        let (count, masters, mut at, len) =
            if is_new { (long(0), long(4), 8, 36) } else { (word(36), word(38), 40, 22) };
        let has_names = blocks.version >= 3000;
        let mut pages = Pages { sheets: Vec::new(), masters: masters as usize, first };
        for page in 0..count {
            if at + 12 > data.len() {
                break;
            }
            budget.memory(size_of::<Entry>())?;
            pages.sheets.push(Entry { objects: long(at), left: long(at + 4), right: long(at + 8) });
            at += len;
            if has_names && (1..=masters).contains(&page) {
                at += 1 + data.get(at).map_or(0, |&len| usize::from(len));
            }
        }
        Ok(pages)
    }

    /// Finds the page of each object. They are in the order of the pages.
    pub(crate) fn number(&self, objects: &mut Objects<'_>) {
        let mut sheets = self.sheets.iter().enumerate();
        // If the file does not say it, there is one page.
        let mut page = usize::from(self.sheets.is_empty());
        let mut left = 0;
        for object in &mut objects.all {
            while left == 0 {
                let Some((number, sheet)) = sheets.next() else { break };
                (page, left) = (number, sheet.objects);
            }
            left = left.saturating_sub(1);
            object.page = page;
        }
    }

    /// The master pages of a page: for one with an even number, and for one with an odd one.
    pub(crate) fn masters_of(&self, page: usize) -> [usize; 2] {
        let sheet = self.sheets.get(page).copied().unwrap_or_default();
        [sheet.left, sheet.right].map(|master| (master as usize).clamp(1, self.masters.max(1)))
    }

    /// The number that a page shows.
    pub(crate) fn shown(&self, page: usize) -> i32 {
        let behind = i32::try_from(page.saturating_sub(self.masters + 1)).unwrap_or(i32::MAX);
        self.first.saturating_add(behind)
    }
}
