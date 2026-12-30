//! From lines and letters to lengths: the paper, and what a paragraph has beside it.

use docmeleon_core::{Length, Unit};
use docmeleon_text::{Alignment, Page, ParaProps, Sides, TabStop};

use crate::letters::Ruler;
use crate::options::Paper;

/// How many letters are an inch, and how many narrow ones.
const LETTERS: i64 = 10;
const NARROW: i64 = 17;
/// The letters of the font are a very little wider than that. With so much more room a line that is full stays one.
const ROOM: Length = Length::points(1);
/// How many lines are an inch.
const LINES: i64 = 6;
/// What holds if a file does not say it, in lines and in letters: the margins above and below, how far the header and the footer are
/// from the edges, how long a line is, and how far tab stops are apart.
const MARGIN: u16 = 6;
const BAND: u16 = 3;
const WIDTH: u16 = 65;
const TAB: u8 = 5;
/// How many lines a page has at least. Less is a label.
const FEW_LINES: u16 = 30;
/// A page of so many lines or more, but less than the next one, is A4.
const A4_LINES: std::ops::Range<u16> = 69..72;
/// How wide letter paper and A4 are.
const LETTER: Length = Length::points(612);
const A4: Length = Length::new(2100, Unit::per_inch(254));

/// The sizes of a document.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Sizes {
    letters: i64,
    /// How many letters a line has.
    width: i64,
    pub(crate) page: Page,
    pub(crate) tab: u8,
}

fn lines(count: u16) -> Length {
    Length::points(i64::from(count) * 72 / LINES)
}

impl Sizes {
    /// From what the options say, how long most lines are, and how far most tab stops are apart.
    pub(crate) fn new(paper: &Paper, width: Option<u8>, tab: Option<u8>) -> Sizes {
        let letters = if paper.is_narrow { NARROW } else { LETTERS };
        let width = paper.width.filter(|&width| width > 0).or(width.map(u16::from)).unwrap_or(WIDTH);
        let mut sizes =
            Sizes { letters, width: width.min(1000).into(), page: Page::default(), tab: tab.unwrap_or(TAB) };
        let page = &mut sizes.page;
        let count = paper.lines.filter(|count| (FEW_LINES..=200).contains(count)).unwrap_or(66);
        page.height = lines(count);
        page.width = if A4_LINES.contains(&count) { A4 } else { LETTER };
        let text = Length::points(72).scaled(sizes.width, letters);
        // Printers begin a bit in from the edge of the paper, and what is said is from there on.
        let beside = (page.width - text).scaled(1, 2).max(Length::points(18)).min(Length::points(72));
        let said = paper.left.filter(|&left| left > 0).map(|left| sizes.letters(left.min(1000).into()));
        let page = &mut sizes.page;
        let left = said.unwrap_or(beside);
        page.width = page.width.max(left + text + ROOM);
        page.margins = Sides {
            top: lines(paper.top.unwrap_or(MARGIN).min(count / 3)),
            right: page.width - left - text - ROOM,
            bottom: lines(paper.bottom.unwrap_or(MARGIN).min(count / 3)),
            left,
        };
        page.header = lines(paper.header.unwrap_or(BAND).min(count / 3));
        page.footer = lines(paper.footer.unwrap_or(BAND).min(count / 3));
        sizes
    }

    /// How wide so many letters are.
    pub(crate) fn letters(&self, count: i64) -> Length {
        Length::points(72).scaled(count, self.letters)
    }

    /// How wide a column of a table is.
    pub(crate) fn column(&self, letters: u16) -> Length {
        self.letters(letters.into()) + ROOM
    }

    /// How long the lines are.
    pub(crate) fn line(&self) -> Length {
        self.letters(self.width)
    }

    /// What a ruler says, for a paragraph that has tabs or not.
    pub(crate) fn props(&self, ruler: Ruler, has_tabs: bool) -> ParaProps {
        let said = |length: Length| (length != Length::ZERO).then_some(length);
        let indent = ruler.indent();
        // A line does not begin before the edge.
        let left = (i64::from(ruler.left & 0x7f) - 1).max(-indent).max(0);
        let right = self.width - i64::from(ruler.right);
        let is_wide_enough = ruler.has_right() && self.width - right > left.max(left + indent);
        let right = self.letters(right).max(-self.page.margins.right);
        ParaProps {
            alignment: ruler.alignment(),
            left: said(self.letters(left)),
            right: said(right).filter(|_| is_wide_enough),
            first_line: said(self.letters(indent)),
            tabs: (has_tabs && ruler.tab != self.tab && ruler.tab > 0).then(|| self.stops(ruler.tab)),
            ..ParaProps::default()
        }
    }

    /// Tab stops up to the end of a line.
    fn stops(&self, tab: u8) -> Vec<TabStop> {
        let places = (1..).map(|n| n * i64::from(tab)).take_while(|&place| place <= self.width.min(255));
        places.map(|place| TabStop { position: self.letters(place), ..TabStop::default() }).collect()
    }
}

impl Ruler {
    /// How much further in the first line is than the others: five bits with a sign.
    pub(crate) fn indent(self) -> i64 {
        i64::from((self.bits << 1) as i8 >> 3)
    }

    /// Whether it says where lines end.
    pub(crate) fn has_right(self) -> bool {
        !matches!(self.right, 0 | 1 | 255)
    }

    /// Along which edge lines are, if not the left one.
    pub(crate) fn alignment(self) -> Option<Alignment> {
        match self.bits & 3 {
            0 => Some(Alignment::Right),
            1 => None,
            2 => Some(Alignment::Justify),
            _ => Some(Alignment::Center),
        }
    }
}
