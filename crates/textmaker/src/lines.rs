//! Lines around something, shades behind it, and their colours.

use docmeleon_core::{Color, Length, Rgb, Unit};
use docmeleon_text::{Border, BorderKind, Borders, Sides};

use crate::bytes::nth;
use crate::file::{File, Version, id};

/// The colours that all documents have.
const COLORS: [[u8; 3]; 16] = [
    [0, 0, 0],
    [0, 0, 255],
    [0, 255, 255],
    [0, 255, 0],
    [255, 0, 255],
    [255, 0, 0],
    [255, 255, 0],
    [255, 255, 255],
    [0, 0, 128],
    [0, 128, 128],
    [0, 128, 0],
    [128, 0, 128],
    [128, 0, 0],
    [128, 128, 0],
    [128, 128, 128],
    [192, 192, 192],
];
const WHITE: u16 = 7;
/// From these numbers on they are those of the document itself. Some files of the third and fourth version have the first of the two.
const OWN: [u16; 2] = [0x200, COLORS.len() as u16];
/// How long the name of such a colour is, which stands before it, and how long all of it is.
const OWN_NAME: [usize; 2] = [20, 40];
const OWN_LEN: usize = 9;
/// Its parts are cyan, magenta, yellow and black, and not red, green and blue.
const IS_INK: u8 = 2;

/// How often a line is there.
const SINGLE: u16 = 1;
const DOUBLE: u16 = 2;
/// Only what is between two paragraphs of the same kind is without a side.
const SIDES: usize = 4;

/// The colours of a document.
#[derive(Clone, Debug, Default)]
pub(crate) struct Colors(Vec<Rgb>);

impl Colors {
    pub(crate) fn new(file: &File<'_>) -> Colors {
        let table = file.table(id::COLORS);
        // One more is counted than there are.
        let count = usize::from(table.count).saturating_sub(1);
        let name = OWN_NAME[usize::from(file.version().is_wide())];
        let of = |entry: &[u8]| {
            let [kind, a, b, c, black] = [0, 1, 2, 3, 4].map(|n| entry[name + n]);
            let left = |ink: u8| {
                let part = u32::from(255 - ink) * u32::from(255 - black);
                ((part + 127) / 255) as u8
            };
            Rgb::from_bytes(if kind == IS_INK { [a, b, c].map(left) } else { [a, b, c] })
        };
        Colors(table.data.chunks_exact(name + OWN_LEN).take(count).map(of).collect())
    }

    /// The colour with a number; none if there is none.
    pub(crate) fn get(&self, number: u16) -> Option<Rgb> {
        if let Some(&color) = COLORS.get(usize::from(number)) {
            return Some(Rgb::from_bytes(color));
        }
        let own = OWN.iter().find_map(|&first| number.checked_sub(first))?;
        self.0.get(usize::from(own)).copied()
    }
}

/// The lines around something, and what is behind it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Around {
    pub(crate) sides: Sides<Option<Border>>,
    pub(crate) fill: Option<Rgb>,
    /// It has a pattern, or a line of a kind that is not known.
    pub(crate) is_near: bool,
}

/// How lines and shades are kept in a version.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Lines<'a> {
    pub(crate) colors: &'a Colors,
    pub(crate) version: Version,
    pub(crate) unit: Unit,
}

impl Lines<'_> {
    /// How many words a line has. In the first versions its colour has no word of its own.
    fn width(self) -> usize {
        if self.version < Version::Third { 4 } else { 5 }
    }

    /// The line at a place, counted in lines, and whether it is as it was.
    pub(crate) fn line(self, record: &[u8], at: usize) -> (Option<Border>, bool) {
        let word = |n| nth(record, at * self.width() + n);
        let (kind, color) =
            if self.width() == 4 { (word(0) & 0xff, word(0) >> 8) } else { (word(0), word(4)) };
        let kind_of = match kind {
            0 => return (None, true),
            DOUBLE => BorderKind::Double,
            _ => BorderKind::Single,
        };
        let border = Border {
            kind: kind_of,
            width: Length::new(word(1).into(), self.unit),
            color: match self.colors.get(color) {
                Some(rgb) if color != 0 => Color::Rgb(rgb),
                _ => Color::Auto,
            },
        };
        (Some(border), matches!(kind, SINGLE | DOUBLE))
    }

    fn sides(self, record: &[u8], first: usize) -> (Sides<Option<Border>>, bool) {
        let [top, bottom, left, right] = [0, 1, 2, 3].map(|side| self.line(record, first + side));
        let is_sure = [top, bottom, left, right].iter().all(|line| line.1);
        (Sides { top: top.0, right: right.0, bottom: bottom.0, left: left.0 }, is_sure)
    }

    /// What a shade comes to, and whether it is that and not a pattern: 1 is as much of the one colour as the percents say, and the
    /// rest of the other one.
    fn shade(self, kind: u16, percent: u16, front: u16, back: u16) -> (Option<Rgb>, bool) {
        let back_color = self.colors.get(back).unwrap_or(Rgb::WHITE);
        if kind == 0 {
            return ((back != WHITE).then_some(back_color), true);
        }
        let front = self.colors.get(front).unwrap_or(Rgb::BLACK);
        let percent = if kind == 1 { i32::from(percent.min(100)) } else { 50 };
        let mix = |front: u16, back: u16| {
            (i32::from(back) + (i32::from(front) - i32::from(back)) * percent / 100) as u16
        };
        let mixed = Rgb {
            red: mix(front.red, back_color.red),
            green: mix(front.green, back_color.green),
            blue: mix(front.blue, back_color.blue),
        };
        (Some(mixed).filter(|&color| color != Rgb::WHITE), kind == 1)
    }

    /// Those of a cell.
    pub(crate) fn of_cell(self, record: &[u8]) -> Around {
        let (sides, is_sure) = self.sides(record, 0);
        let rest = |n| nth(record, SIDES * self.width() + 1 + n);
        let (fill, is_plain) = if self.width() == 4 {
            self.shade(rest(0) >> 8, rest(1) & 0xff, rest(0) & 15, rest(0) >> 4 & 15)
        } else {
            self.shade(rest(0) >> 8, rest(1) & 0xff, rest(2), rest(3))
        };
        Around { sides, fill, is_near: !(is_sure && is_plain) }
    }

    /// Those of a paragraph, with the room between them and its text.
    pub(crate) fn of_paragraph(self, record: &[u8]) -> (Borders, Around) {
        // The first is not known, and never there.
        let (sides, is_sure) = self.sides(record, 1);
        let rest = |n| nth(record, (SIDES + 1) * self.width() + 1 + n);
        let [left, top, right, bottom] = [0, 1, 2, 3].map(|n| Length::new(rest(n).into(), self.unit));
        let has = |side: Option<Border>, room| if side.is_some() { room } else { Length::ZERO };
        let room = Sides {
            top: has(sides.top, top),
            right: has(sides.right, right),
            bottom: has(sides.bottom, bottom),
            left: has(sides.left, left),
        };
        let (fill, is_plain) = match self.version {
            Version::First => {
                // The percents are with the kind of shade.
                let kind = rest(4) >> 8;
                self.shade(kind.min(1), kind.saturating_sub(1), rest(4) & 15, rest(4) >> 4 & 15)
            }
            Version::Second => self.shade(rest(4) >> 8, rest(5) & 0xff, rest(4) & 15, rest(4) >> 4 & 15),
            _ => self.shade(rest(4) >> 8, rest(5) & 0xff, rest(6), rest(7)),
        };
        let around =
            Around { sides, fill, is_near: !(is_sure && is_plain) || self.line(record, 0).0.is_some() };
        (Borders { sides, between: None, room }, around)
    }
}
