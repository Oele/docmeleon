//! What holds for pages and lines until something else is said.

use std::sync::Arc;

use docmeleon_core::{Color, Length, Rgb};
use docmeleon_text::{Alignment, Page, Sides, TabKind};

use crate::codes::word;
use crate::file::{FOOTER_PLACE, Field, Fields, HEADER_PLACE, LINES, PAGE, PAGE_NUMBERS, TABS, TEXT_CLASS};
use crate::fonts::FontId;

/// Lengths in files are in 1440ths of an inch, and counted from the top and the left of the paper.
pub(crate) fn length(count: i64) -> Length {
    Length::twips(count)
}

/// How lines are.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Lines {
    pub(crate) font: FontId,
    /// The table of letters, if it is another than that of the document.
    pub(crate) page: Option<u16>,
    /// Between which places lines are, both from the left of the paper.
    pub(crate) left: i64,
    pub(crate) right: i64,
    /// From one line to the next if nothing is between them.
    pub(crate) height: i64,
    /// How many halves of that there are from line to line.
    pub(crate) halves: i64,
    /// Whether the program may end lines elsewhere, so that a line end within a paragraph means nothing.
    pub(crate) is_adjusted: bool,
    /// How many letters may be missing at the end of a line before a word is parted.
    pub(crate) zone: i64,
    pub(crate) alignment: Alignment,
    pub(crate) color: Option<Color>,
    /// Whether numbers stand beside the lines.
    pub(crate) has_numbers: bool,
    pub(crate) stops: Stops,
}

impl Default for Lines {
    fn default() -> Lines {
        Lines {
            font: FontId::default(),
            page: None,
            left: 1440,
            right: 10_800,
            height: 240,
            halves: 2,
            is_adjusted: true,
            zone: 6,
            alignment: Alignment::Left,
            color: None,
            has_numbers: false,
            stops: Stops::default(),
        }
    }
}

impl Lines {
    /// Takes what a field or a code says of lines. What it does not say stays as it is.
    pub(crate) fn take(&mut self, data: &[u8]) {
        let number = |at: usize, least: u16, most: u16| {
            word(data, at).filter(|number| (least..=most).contains(number)).map(i64::from)
        };
        let set = |to: &mut i64, number: Option<i64>| *to = number.unwrap_or(*to);
        self.font = FontId::read(data, 2).unwrap_or(self.font);
        self.page = word(data, 9).filter(|&page| page != 0);
        set(&mut self.left, number(11, 0, MOST));
        set(&mut self.right, number(13, 1, MOST));
        set(&mut self.height, number(15, 1, 1440));
        if self.right < self.left + 144 {
            self.right = self.left + 144;
        }
        let byte = |at: usize| data.get(at).copied();
        if let Some(halves @ 1..=8) = byte(17) {
            self.halves = halves.into();
        }
        self.is_adjusted = byte(18).map_or(self.is_adjusted, |state| state != 0);
        self.zone = byte(20).map_or(self.zone, i64::from).min(20);
        self.alignment = match byte(23) {
            Some(1) => Alignment::Left,
            Some(2) => Alignment::Right,
            Some(3) => Alignment::Center,
            Some(4) => Alignment::Justify,
            _ => self.alignment,
        };
        self.has_numbers = matches!(byte(24), Some(1 | 2));
        self.color = word(data, 27).and_then(color);
    }

    /// From line to line.
    pub(crate) fn spacing(&self) -> i64 {
        self.height * self.halves / 2
    }
}

/// A colour by its number.
pub(crate) fn color(number: u16) -> Option<Color> {
    let rgb = match number & 0xff {
        0x01 => [0, 0, 255],
        0x02 => [255, 0, 0],
        0x03 => [255, 0, 255],
        0x04 => [0, 128, 0],
        0x05 => [0, 255, 255],
        0x06 => [255, 255, 0],
        0x08 => [0, 0, 0],
        0x10 => [128, 64, 0],
        _ => return None,
    };
    Some(Color::Rgb(Rgb::from_bytes(rgb)))
}

/// The places to which tabs go.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Stops {
    /// They are counted in letters, and the first letter of a line is number 1.
    in_letters: bool,
    all: Arc<[(u8, u16)]>,
}

impl Stops {
    /// Reads them from a field or a code. The byte before them says how they are counted. There can be another before that one, and
    /// some programs leave out both.
    pub(crate) fn read(data: &[u8]) -> Stops {
        let (head, stops) = data.split_at(data.len() % 3);
        let stops = stops.as_chunks::<3>().0.iter();
        Stops {
            in_letters: head.last() != Some(&1),
            all: stops
                .map(|&[kind, high, low]| (kind, u16::from_be_bytes([high, low])))
                .filter(|stop| stop.1 > 0)
                .collect(),
        }
    }

    pub(crate) fn count(&self) -> usize {
        self.all.len()
    }

    /// Where they are from the left margin on, when a letter is so wide.
    pub(crate) fn places(&self, column: i64) -> impl Iterator<Item = Stop> + '_ {
        self.all.iter().map(move |&(kind, place)| {
            let place = i64::from(place);
            Stop { kind, place: if self.in_letters { (place - 1) * column } else { place } }
        })
    }
}

/// A place to which a tab goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Stop {
    /// What text does there.
    pub(crate) kind: u8,
    /// Where, from the left margin on.
    pub(crate) place: i64,
}

impl Stop {
    pub(crate) fn tab_kind(self) -> TabKind {
        match self.kind {
            // A period, a comma or a colon is at that place.
            1 | 2 | 5 => TabKind::Decimal,
            3 => TabKind::Center,
            4 => TabKind::Right,
            _ => TabKind::Left,
        }
    }
}

/// How pages are.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Format<'a> {
    width: i64,
    depth: i64,
    /// The first line on the first page and on the others, and the last one: where the foot of the letters is.
    first: i64,
    later: i64,
    last: i64,
    /// The number of the first page, if it does not go on from the one before.
    pub(crate) number: Option<u32>,
    /// Page numbers are in capital Roman figures.
    pub(crate) is_roman: bool,
    pub(crate) lines: Lines,
    pub(crate) header: Band<'a>,
    pub(crate) footer: Band<'a>,
}

impl Default for Format<'_> {
    fn default() -> Self {
        Format {
            width: 12_240,
            depth: 15_840,
            first: 1680,
            later: 1680,
            last: 14_400,
            number: None,
            is_roman: false,
            lines: Lines::default(),
            header: Band::default(),
            footer: Band::default(),
        }
    }
}

/// The text of headers or of footers.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Band<'a> {
    /// There is none on the first page.
    pub(crate) starts_later: bool,
    /// The foot of the letters of its first line.
    start: i64,
    /// Texts, with the pages that each is for and where it is in the file.
    pub(crate) texts: Vec<(Pages, usize, &'a [u8])>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Pages {
    All,
    Odd,
    Even,
}

/// No page is longer or wider than 22 inches.
const MOST: u16 = 31_680;

impl<'a> Format<'a> {
    /// Takes what is in the field of a format.
    pub(crate) fn take(&mut self, field: Field<'a>) {
        for Field { kind, bytes, .. } in Fields::new(field.bytes, field.place) {
            let number = |at: usize| word(bytes, at).filter(|&number| (1..=MOST).contains(&number));
            let set = |to: &mut i64, at: usize| *to = number(at).map_or(*to, i64::from);
            match kind {
                PAGE => {
                    set(&mut self.width, 4);
                    set(&mut self.depth, 6);
                    set(&mut self.first, 8);
                    set(&mut self.later, 10);
                    set(&mut self.last, 12);
                }
                PAGE_NUMBERS => {
                    self.number = number(0).map(u32::from);
                    self.is_roman = bytes.get(4) == Some(&1);
                }
                LINES => self.lines.take(bytes),
                TABS => self.lines.stops = Stops::read(bytes),
                _ => {}
            }
        }
    }

    /// Takes a field that says where headers and footers are, or what is in them. `false` if it is another one.
    pub(crate) fn take_band(&mut self, Field { place, kind, bytes }: Field<'a>) -> bool {
        match kind {
            HEADER_PLACE | FOOTER_PLACE => {
                let band = if kind == HEADER_PLACE { &mut self.header } else { &mut self.footer };
                let start = word(bytes, 1).map_or(0, i64::from);
                *band = Band { starts_later: bytes.first() == Some(&1), start, texts: Vec::new() };
            }
            [TEXT_CLASS, number @ 1..=6] => {
                let pages = [Pages::All, Pages::Odd, Pages::Even][usize::from((number - 1) % 3)];
                let band = if number <= 3 { &mut self.header } else { &mut self.footer };
                if !bytes.is_empty() && band.texts.len() < 100 {
                    band.texts.push((pages, place, bytes));
                }
            }
            _ => return false,
        }
        true
    }

    /// How much lower the text begins on the first page than on the others.
    pub(crate) fn sinks(&self) -> i64 {
        self.first - self.later
    }

    /// Lines go on beyond the paper.
    pub(crate) fn is_too_narrow(&self) -> bool {
        self.lines.right > self.width
    }

    /// The paper and its margins, with so many lines in the footer. It is so wide that lines fit on it.
    pub(crate) fn page(&self, footer_lines: usize) -> Page {
        let Lines { left, height, .. } = self.lines;
        let half = self.depth / 2;
        let below = |line: i64| (self.depth - line).max(0);
        let footer = self.footer.start + height * (footer_lines.clamp(1, 1000) as i64 - 1);
        let width = self.width.max(self.lines.right);
        Page {
            width: length(width),
            height: length(self.depth),
            margins: Sides {
                top: length((self.later - height).clamp(0, half)),
                bottom: length(below(self.last).min(half)),
                left: length(left),
                right: length((width - self.right()).max(0)),
            },
            header: length((self.header.start - height).clamp(0, half)),
            footer: length(below(footer).min(half)),
            ..Page::default()
        }
    }

    /// Where the text of the pages ends at the right. Letters can be a trifle wider than they should, and a full line has to fit all
    /// the same.
    pub(crate) fn right(&self) -> i64 {
        self.lines.right + 20
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stops_with_and_without_a_unit() {
        let places = |data: &[u8]| {
            let stops = Stops::read(data);
            stops.places(120).map(|stop| (stop.kind, stop.place)).collect::<Vec<_>>()
        };
        assert_eq!(places(&[0, 0, 0, 0, 6, 1, 0, 11]), [(0, 600), (1, 1200)]);
        assert_eq!(places(&[0, 1, 4, 0x18, 0x9c]), [(4, 6300)]);
        assert_eq!(places(&[1, 1, 8, 0x71]), [(1, 2161)]);
        assert_eq!(places(&[0, 3, 0, 5, 4, 0, 15]), [(3, 480), (4, 1680)]);
        assert_eq!(places(&[0, 0]), []);
        assert_eq!(places(&[]), []);
        assert_eq!(places(&[0, 0, 0, 0, 0]), []);
    }
}
