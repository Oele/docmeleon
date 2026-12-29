//! How letters and paragraphs look, and the pages that say so of a text: 128 bytes each, with places in the text, then for each
//! stretch between two of them where on the page its bytes are, and how many stretches there are in the last byte.

use docmeleon_core::{Budget, Error};

use crate::little::{long, word};

const PAGE: usize = 128;

/// How letters look. What a file does not say is 0.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Look {
    /// 1 bold, 2 italic, 4 struck through.
    pub style: u8,
    /// What Works put here instead of the letter.
    pub special: bool,
    /// The code of the font.
    pub font: u8,
    /// There is a line under it.
    pub underline: bool,
    /// In half points; 0 is 12 points.
    pub size: u8,
    /// Above the line, or below it if negative.
    pub raised: i8,
    /// The number of the colour.
    pub color: u8,
}

impl Look {
    pub(crate) fn parse(bytes: &[u8]) -> Look {
        let byte = |at: usize| bytes.get(at).copied().unwrap_or(0);
        // The second byte says which of the others hold.
        let of = |bit: u8, at: usize| if byte(1) & bit != 0 { byte(at) } else { 0 };
        Look {
            style: byte(0) & 7,
            special: byte(1) & 2 != 0,
            font: of(8, 2),
            underline: of(0x20, 3) & 0x20 != 0,
            size: of(0x10, 4),
            raised: of(0x40, 5) as i8,
            color: of(0x80, 7),
        }
    }
}

/// A tab stop.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Tab {
    /// Twips from the left margin.
    pub at: u16,
    /// The kind in the lowest two bits, and what fills the room before it in those from 8 on.
    pub kind: u8,
}

/// How a paragraph stands. Lengths are in twips.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct Stand {
    /// 0 left, 1 in the middle, 2 right, 3 both.
    pub alignment: u8,
    /// Its lines stay on one page.
    pub keep_together: bool,
    /// It stays on the page of the next one.
    pub keep_with_next: bool,
    /// The kind of line around it, and in versions for DOS and in Works 2 the colour of that in the upper half.
    pub border: u8,
    /// On which sides that is: above, below, left and right.
    pub sides: [bool; 4],
    /// The colour of the line from Works 3 on.
    pub border_color: u8,
    /// It has a bullet.
    pub bullet: bool,
    /// The size of the bullet, in half points.
    pub bullet_size: u8,
    /// The tab stops.
    pub tabs: Vec<Tab>,
    /// From the right margin.
    pub right: i16,
    /// From the left margin.
    pub left: i16,
    /// The first line from the others.
    pub first: i16,
    /// The height of lines, 240 for one; 0 as the letters need.
    pub spacing: i16,
    /// Room above it.
    pub above: u16,
    /// Room below it.
    pub below: u16,
    /// Its background: a colour for the one and one for the other part of a pattern, and the pattern.
    pub shade: [u8; 3],
    /// Something about it is not known, and what comes after that could not be read.
    pub is_whole: bool,
}

impl Stand {
    /// `bytes` as a page has them: three that are always 0, and then a code and what it is, again and again.
    pub(crate) fn parse(bytes: &[u8]) -> Stand {
        let mut out = Stand { is_whole: true, ..Stand::default() };
        let mut rest = bytes.get(3..).unwrap_or_default();
        while let Some((&code, after)) = rest.split_first() {
            let len = match code {
                0x05 | 0x07..=0x0e | 0x10 | 0x18..=0x1b => 1,
                0x0f => 1 + usize::from(after.first().copied().unwrap_or(0)),
                0x11..=0x17 => 2,
                _ => usize::MAX,
            };
            let Some((value, after)) = after.split_at_checked(len) else {
                out.is_whole = false;
                break;
            };
            rest = after;
            let byte = value.first().copied().unwrap_or(0);
            let twips = word(value, 0).unwrap_or(0);
            match code {
                0x05 => out.alignment = byte,
                0x07 => out.keep_together = byte == 1,
                0x08 => out.keep_with_next = byte == 1,
                0x09 => out.border = byte,
                0x0a..=0x0d => out.sides[usize::from(code - 0x0a)] = byte != 0,
                0x0e => out.bullet = byte != 0,
                0x0f => out.tabs = tabs(&value[1..]).unwrap_or_default(),
                0x10 => out.bullet_size = byte,
                0x11 => out.right = twips as i16,
                0x12 => out.left = twips as i16,
                0x13 => out.left = out.left.saturating_add(twips as i16),
                0x14 => out.first = twips as i16,
                0x15 => out.spacing = twips as i16,
                0x16 => out.above = twips,
                0x17 => out.below = twips,
                0x18 => out.border_color = byte,
                _ => out.shade[usize::from(code - 0x19)] = byte,
            }
        }
        out
    }
}

/// The tab stops after the length: how many are taken away and where those are, how many there are, where, and of what kind.
fn tabs(value: &[u8]) -> Option<Vec<Tab>> {
    let gone = 2 * usize::from(*value.first()?);
    let value = value.get(1 + gone..)?;
    let count = usize::from(*value.first()?);
    let kinds = value.get(1 + 2 * count..)?;
    let stop =
        |at: usize| Some(Tab { at: word(value, 1 + 2 * at)?, kind: kinds.get(at).copied().unwrap_or(0) });
    (0..count).map(stop).collect()
}

/// A stretch of a text with its bytes.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Run<'a> {
    pub start: u32,
    pub end: u32,
    pub bytes: &'a [u8],
}

/// All stretches that the pages in `index` say something of, in order, and how much of it is damaged. An index has a place in the
/// text for each page, one for the end, and then the numbers of the pages.
pub(crate) fn runs<'a>(
    data: &'a [u8],
    index: &[u8],
    budget: &mut Budget,
) -> Result<(Vec<Run<'a>>, usize), Error> {
    let pages = index.len().saturating_sub(4) / 6;
    let (mut out, mut damaged): (Vec<Run<'a>>, usize) = (Vec::new(), 0);
    for number in 0..pages {
        let at = usize::from(word(index, 4 * (pages + 1) + 2 * number).unwrap_or(0)) * PAGE;
        let page = data.get(at..at + PAGE).unwrap_or_default();
        let count = usize::from(page.last().copied().unwrap_or(0));
        budget.work(count + 1)?;
        budget.memory(count * size_of::<Run<'_>>())?;
        if count == 0 || 5 * count + 4 >= PAGE {
            damaged += 1;
            continue;
        }
        for n in 0..count {
            let (start, end) = (long(page, 4 * n).unwrap_or(0), long(page, 4 * n + 4).unwrap_or(0));
            let place = usize::from(page[4 * (count + 1) + n]);
            let bytes = page.get(place).map(|&len| place + 1..place + 1 + usize::from(len));
            let bytes = bytes.and_then(|range| page.get(range)).unwrap_or_default();
            if start >= end || out.last().is_some_and(|last| last.end > start) {
                damaged += 1;
                continue;
            }
            out.push(Run { start, end, bytes: if place == 0 { &[] } else { bytes } });
        }
    }
    Ok((out, damaged))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn letters_say_which_bytes_hold() {
        let look = Look::parse(&[3, 0x7a, 9, 0x20, 20, 0xff, 0, 6]);
        let expected =
            Look { style: 3, special: true, font: 9, underline: true, size: 20, raised: -1, color: 0 };
        assert_eq!(look, expected);
        assert_eq!(Look::parse(&[0, 0, 9, 0x20, 20, 1, 0, 6]), Look::default());
        assert_eq!(Look::parse(&[0, 0x80, 0, 0, 0, 0, 0, 6]).color, 6);
        assert_eq!(Look::parse(&[]), Look::default());
    }

    #[test]
    fn paragraphs_have_codes() {
        let stand = Stand::parse(&[
            0, 0, 0, 5, 3, 0x0f, 8, 0, 2, 0xe0, 0x10, 0xc0, 0x21, 1, 2, 0x12, 0xa0, 5, 0x13, 0x60, 0xfa,
        ]);
        assert_eq!((stand.alignment, stand.left, stand.is_whole), (3, 0, true));
        assert_eq!(stand.tabs, [Tab { at: 4320, kind: 1 }, Tab { at: 8640, kind: 2 }]);
        // A code that is not known has no length.
        let stand = Stand::parse(&[0, 0, 0, 5, 1, 0x40, 9, 5, 2]);
        assert_eq!((stand.alignment, stand.is_whole), (1, false));
        assert_eq!(Stand::parse(&[]), Stand { is_whole: true, ..Stand::default() });
    }

    #[test]
    fn a_page_that_is_none_is_damage() {
        let limits = docmeleon_core::Limits::default();
        let mut budget = Budget::new(&limits);
        let index = [0, 1, 0, 0, 9, 1, 0, 0, 1, 0];
        let (found, damaged) = runs(&[0; 256], &index, &mut budget).unwrap();
        assert_eq!((found.len(), damaged), (0, 1));
        let (found, damaged) = runs(&[], &[], &mut budget).unwrap();
        assert_eq!((found.len(), damaged), (0, 0));
    }
}
