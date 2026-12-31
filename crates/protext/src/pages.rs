//! How the pages are.

use docmeleon_core::{Length, Unit};
use docmeleon_text::{Page, Sides};

use crate::commands::Measure;
use crate::file::Paper;

const MILLIMETRE: i64 = Length::PER_INCH * 10 / 254;
/// The paper of the country and the time, and that of America, which has the length of what hangs together.
const A4: [Length; 2] = [Length::from_smallest(210 * MILLIMETRE), Length::from_smallest(297 * MILLIMETRE)];
const LETTER: [Length; 2] = [Length::points(612), Length::points(792)];
/// What no printer prints at each side.
const EDGE: Length = Length::points(18);
/// What is free at the left if a file says nothing, as a text of the program has it.
const SIDE: Measure = Measure::Own(5000);
/// Letters can be a trifle wider than they should: a full line has to fit all the same.
const SPARE: Length = Length::points(3);
/// No page is longer or wider than 22 inches.
const MOST: Length = Length::points(1584);

/// What a file says of its pages. Counts are of lines, at the sides of letters.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Sheet {
    pub(crate) length: Option<Measure>,
    width: Option<Length>,
    pub(crate) top: Measure,
    pub(crate) bottom: Measure,
    /// What is free below the header, and above the footer.
    pub(crate) header: Measure,
    pub(crate) footer: Measure,
    /// `None` if the file does not say it.
    pub(crate) side: Option<Measure>,
    /// What is free at the right, if the file says it.
    right: Option<Length>,
    pub(crate) is_wide: bool,
}

/// What a line and a letter are high and wide.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Grid {
    pub(crate) line: Length,
    pub(crate) column: Length,
}

impl Default for Sheet {
    /// What version 6 has. What the others had is not known.
    fn default() -> Sheet {
        let lines = |count: i64| Measure::Own(count * 1000);
        Sheet {
            length: None,
            width: None,
            top: lines(6),
            bottom: lines(6),
            header: lines(2),
            footer: lines(2),
            side: None,
            right: None,
            is_wide: false,
        }
    }
}

impl Measure {
    fn length(self, own: Length) -> Length {
        match self {
            Measure::Own(amount) => own.scaled(amount, 1000),
            Measure::Length(length) => length,
        }
        .min(MOST)
    }
}

impl Sheet {
    pub(crate) fn of(paper: &Paper) -> Sheet {
        let exact = |size: u16| Length::new(size.into(), Unit::per_inch(3600));
        let length = |size: u16| Measure::Length(exact(size));
        let is_size = |size: u16| size >= 3600;
        Sheet {
            length: is_size(paper.height).then(|| length(paper.height)),
            width: is_size(paper.width).then(|| exact(paper.width)),
            top: length(paper.top),
            bottom: length(paper.bottom),
            header: length(paper.header),
            footer: length(paper.footer),
            side: Some(length(paper.left)),
            right: Some(exact(paper.right)),
            is_wide: false,
        }
    }

    /// Nothing is free at any side.
    pub(crate) fn clear(&mut self) {
        let none = Measure::Own(0);
        [self.top, self.bottom, self.header, self.footer] = [none; 4];
        self.side = Some(none);
        self.right = self.right.map(|_| Length::ZERO);
    }

    /// The page, for lines of so many letters, and with so many lines in the header and in the footer.
    pub(crate) fn page(&self, columns: u32, bands: [usize; 2], grid: Grid) -> Page {
        let lines = |measure: Measure| measure.length(grid.line);
        let said = self.length.map(lines).filter(|&length| length >= Length::points(72));
        // 70 lines are a trifle less than the paper.
        let is_a4 = |length: Length| length > A4[1] - grid.line && length < A4[1] + grid.line;
        let height = said.filter(|&length| !is_a4(length)).unwrap_or(A4[1]);
        let usual = if height == LETTER[1] { LETTER[0] } else { A4[0] };
        let (height, width) = (height, self.width.unwrap_or(usual));
        let (height, width) = if self.is_wide { (width, height) } else { (height, width) };
        let band = |count: usize, free: Measure| {
            let own = grid.line.scaled(count.min(20) as i64, 1);
            if count == 0 { Length::ZERO } else { own + lines(free) }
        };
        let [top, bottom] = [self.top, self.bottom].map(|margin| lines(margin).max(EDGE));
        let half = height.scaled(1, 2) - Length::points(36);
        let text = grid.column.scaled(columns.into(), 1) + SPARE;
        let left = self.side.unwrap_or(SIDE).length(grid.column).max(EDGE);
        let left = if self.side.is_none() && left + text + EDGE > width { EDGE } else { left };
        let width = width.max(left + text + EDGE).min(MOST);
        let free = (width - left - text).max(EDGE);
        let right = self.right.map_or(free, |right| right.max(EDGE).min(free));
        Page {
            width,
            height,
            margins: Sides {
                top: (top + band(bands[0], self.header)).min(half),
                bottom: (bottom + band(bands[1], self.footer)).min(half),
                left: left.min(width.scaled(1, 2)),
                right: right.min(width.scaled(1, 3)),
            },
            header: top.min(half),
            footer: bottom.min(half),
            ..Page::default()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const GRID: Grid = Grid { line: Length::points(12), column: Length::points(72).scaled(1, 10) };

    #[test]
    fn pages() {
        let page = Sheet::default().page(70, [0, 1], GRID);
        assert_eq!([page.width, page.height], A4);
        assert_eq!(page.margins.left, Length::points(36));
        assert_eq!((page.margins.top, page.margins.bottom), (Length::points(72), Length::points(108)));
        assert_eq!((page.header, page.footer), (Length::points(72), Length::points(72)));
        // Eight lines to an inch, on the paper of America.
        let small = Grid { line: Length::points(9), ..GRID };
        let lines = |count: i64| Measure::Own(count * 1000);
        let sheet = Sheet { length: Some(lines(88)), top: lines(0), bottom: lines(12), ..Sheet::default() };
        let page = sheet.page(70, [0, 0], small);
        assert_eq!([page.width, page.height], LETTER);
        assert_eq!((page.margins.top, page.margins.bottom), (EDGE, Length::points(108)));
        // Lines that need more.
        assert!(sheet.page(132, [0, 0], small).width > Length::points(950));
        let wide = Sheet { is_wide: true, ..Sheet::default() }.page(70, [0, 0], GRID);
        assert_eq!([wide.height, wide.width], A4);
    }

    #[test]
    fn paper() {
        let paper = Paper {
            height: 42128,
            width: 29764,
            top: 3600,
            bottom: 3600,
            left: 3600,
            right: 7200,
            header: 1200,
            footer: 1200,
        };
        let page = Sheet::of(&paper).page(53, [1, 0], GRID);
        assert_eq!(page.margins.left, Length::points(72));
        assert_eq!(page.margins.top, Length::points(72 + 12 + 24));
        assert!(page.width - page.margins.left - page.margins.right > GRID.column.scaled(53, 1));
        assert!(page.margins.right > Length::points(135));
        // Nothing of it can be.
        Sheet::of(&Paper::default()).page(255, [99, 99], GRID);
    }
}
