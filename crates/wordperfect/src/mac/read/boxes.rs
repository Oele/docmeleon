//! What codes say of boxes, and of the lines around paragraphs.

use docmeleon_core::{Color, Length, Rgb};
use docmeleon_text::*;

use super::state::{color, ink};
use super::{long, units, word};
use crate::build::state::length;

/// How long the code of a box is before the text below the box.
const HEAD: usize = 78;
/// How long what a code says of lines is before the lines, and each of those.
const LINES: usize = 62;
const LINE: usize = 10;

/// A box with a picture, a text or a formula.
pub(super) struct NewBox<'a> {
    /// It stands in the line like a letter.
    pub(super) is_letter: bool,
    /// The number of the resource with what is in it.
    pub(super) number: u16,
    /// How wide and how high it is, without the text below it.
    pub(super) size: [i32; 2],
    /// How wide it is with that.
    pub(super) width: i32,
    /// The text below it, and what else comes after the head.
    pub(super) caption: &'a [u8],
    pub(super) rest: &'a [u8],
}

impl<'a> NewBox<'a> {
    pub(super) fn new(data: &'a [u8]) -> Option<NewBox<'a>> {
        let (head, rest) = data.split_at_checked(HEAD)?;
        let two = |at: usize| [at, at + 4].map(|at| long(head, at).map_or(0, units).max(0));
        let (own, asked, whole) = (two(20), two(28), two(60));
        let len = usize::from(word(rest, 0)?);
        let (caption, rest) = rest[2..].split_at(len.min(rest.len() - 2));
        let size = if caption.is_empty() && !whole.contains(&0) {
            whole
        } else if !asked.contains(&0) {
            asked
        } else if own.contains(&0) || whole[0] == 0 {
            own
        } else {
            // With a text below it only the width is that of the picture.
            let high = i64::from(own[1]) * i64::from(whole[0]) / i64::from(own[0]);
            [whole[0], i32::try_from(high).unwrap_or(0)]
        };
        let is_letter = head[14] & 3 == 2;
        let number = word(head, 50)?;
        Some(NewBox { is_letter, number, size, width: whole[0].max(size[0]), caption, rest })
    }
}

/// The kind of picture that a resource has, if it is known.
pub(super) fn picture_kind(data: &[u8]) -> Option<PictureKind> {
    match data {
        [0xff, b'W', b'P', b'C', ..] => Some(PictureKind::Wpg),
        // After its length and its edges it says which version it is.
        [_, _, _, _, _, _, _, _, _, _, 0x11, 1, ..] | [_, _, _, _, _, _, _, _, _, _, 0, 0x11, 2, ..] => {
            Some(PictureKind::Pict)
        }
        _ => None,
    }
}

/// How much of what codes say of lines is for what held before.
fn before(data: &[u8]) -> Option<usize> {
    match word(data, 0)? & 0x1f {
        0 => Some(2),
        _ => Some(LINES + LINE * usize::from(*data.get(LINES - 1)?)),
    }
}

/// The lines around paragraphs or letters, and what is behind them, as a code says it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct Around {
    pub(super) borders: Option<Borders>,
    pub(super) fill: Option<Color>,
}

pub(super) fn around(data: &[u8]) -> Option<Around> {
    const IS_ON: u16 = 0x8000;
    const HAS_FILL: u16 = 0x4000;
    const HAS_LINE_BELOW: u16 = 0x1000;
    let data = data.get(before(data)?..)?;
    let flags = word(data, 0)?;
    if flags & IS_ON == 0 || flags & 0x1f == 0 {
        return Some(Around::default());
    }
    let (head, lines) = data.split_at_checked(LINES)?;
    let ink = ink(color(head, 34).unwrap_or(Rgb::BLACK));
    let mut borders = Borders::default();
    for &[sides, thick, ..] in lines.as_chunks::<LINE>().0.iter().take(head[LINES - 1].into()) {
        // It is as many points thick as the number of its style.
        let width = Length::points(thick.into());
        let line = (thick > 0).then_some(Border { kind: BorderKind::Single, width, color: ink });
        let own = &mut borders.sides;
        // Of more lines at a side there is room for the first one.
        for (bit, side) in
            [&mut own.top, &mut own.left, &mut own.bottom, &mut own.right].into_iter().enumerate()
        {
            if sides >> bit & 1 != 0 && side.is_none() {
                *side = line;
            }
        }
        if sides == 0 && flags & HAS_LINE_BELOW != 0 {
            // Below each paragraph.
            (own.bottom, borders.between) = (line, line);
        }
    }
    let room = |at: usize| length(long(head, at).map_or(0, units).max(0));
    let is_there = borders != Borders::default();
    borders.room = Sides { top: room(18), left: room(22), bottom: room(26), right: room(30) };
    Some(Around {
        borders: is_there.then_some(borders),
        fill: color(head, 40)
            .filter(|_| flags & HAS_FILL != 0)
            .map(|color| Color::Rgb(mixed(color, &head[52..60]))),
    })
}

/// What a colour looks like that is only where a pattern has a bit, with white between.
fn mixed(color: Rgb, pattern: &[u8]) -> Rgb {
    let (some, all) = (pattern.iter().map(|byte| byte.count_ones()).sum::<u32>(), 8 * pattern.len() as u32);
    let of = |part: u16| (0xffff - u32::from(0xffff - part) * some / all.max(1)) as u16;
    Rgb { red: of(color.red), green: of(color.green), blue: of(color.blue) }
}
