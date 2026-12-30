//! What GEM has by number: pens, patterns and broken lines. The patterns were read dot by dot from the pictures of them in the
//! documentation for TOS and in Digital Research's guide; the lines are told there as bits.

use crate::image::{BLACK, Dot};

/// Rows of dots from the top, the highest bit at the left. There are as many dots in a row as there are rows.
type Rows = &'static [u16];

pub(super) const PLAIN: Rows = &[0xffff; 16];
pub(super) const HOLLOW: Rows = &[0; 16];

/// From white over grey to black, and then all kinds of things.
const PATTERNS: [Rows; 24] = [
    &[0x4400, 0, 0x1100, 0, 0x4400, 0, 0x1100, 0],
    &[0x5500, 0, 0x5500, 0, 0x5500, 0, 0x5500, 0],
    &[0x5500, 0x2200, 0x5500, 0x8800, 0x5500, 0x2200, 0x5500, 0x8800],
    &[0x5500, 0xaa00, 0x5500, 0xaa00, 0x5500, 0xaa00, 0x5500, 0xaa00],
    &[0xdd00, 0xaa00, 0x7700, 0xaa00, 0xdd00, 0xaa00, 0x7700, 0xaa00],
    &[0xff00, 0xaa00, 0xff00, 0xaa00, 0xff00, 0xaa00, 0xff00, 0xaa00],
    &[0xff00, 0xbb00, 0xff00, 0xee00, 0xff00, 0xbb00, 0xff00, 0xee00],
    PLAIN,
    &[0x0200, 0xff00, 0x2000, 0x2000, 0x2000, 0xff00, 0x0200, 0x0200],
    &[0x0400, 0x0800, 0x1000, 0x2000, 0x5000, 0x8800, 0x0500, 0x0200],
    &[0xa000, 0, 0, 0x0400, 0x0a00, 0, 0, 0x4000],
    &[0x4100, 0x8000, 0x8000, 0xaa00, 0x1400, 0x0800, 0x0800, 0xaa00],
    &[0x0800, 0x1000, 0x2000, 0, 0x0200, 0x0100, 0x8000, 0],
    &[
        0x1800, 0x9981, 0xb1b1, 0x3636, 0x0606, 0x6060, 0x636c, 0xc30c, 0x1800, 0x9981, 0xb1b1, 0x3636,
        0x0606, 0x6060, 0x636c, 0xc30c,
    ],
    &[0, 0, 0, 0x0100, 0, 0x0004, 0, 0x2000, 0, 0, 0, 0x0100, 0, 0x0004, 0, 0x2000],
    &[0x7c00, 0x3e00, 0x1b00, 0xb100, 0xe300, 0xc700, 0x8d00, 0xd800],
    &[0, 0xaa00, 0, 0x2200, 0x0500, 0x8800, 0x5000, 0x2200],
    &[0, 0x0200, 0, 0xaa00, 0, 0x0200, 0, 0x2200],
    &[0xe300, 0xdd00, 0x2600, 0x3e00, 0x3e00, 0xdd00, 0x6200, 0xe300],
    &[0x1000, 0x1000, 0x2800, 0xc700, 0x0100, 0x0100, 0x8200, 0x7c00],
    &[0x3000, 0x4800, 0x8400, 0x0300, 0xc000, 0x2000, 0x1000, 0x1000],
    &[0x1e00, 0x1e00, 0x1e00, 0x1e00, 0xe100, 0xe100, 0xe100, 0xe100],
    &[0x0100, 0x8300, 0xc700, 0xef00, 0xff00, 0xef00, 0xc700, 0x8300],
    &[0x2200, 0x4400, 0x8800, 0xff00, 0x1100, 0x8800, 0x4400, 0xff00],
];

/// Lines, near each other and then further apart.
const HATCHES: [Rows; 12] = [
    &[0x2000, 0x4000, 0x8000, 0x0100, 0x0200, 0x0400, 0x0800, 0x1000],
    &[0x0c00, 0x1800, 0x3000, 0x6000, 0xc000, 0x8100, 0x0300, 0x0600],
    &[0x4800, 0x3000, 0x3000, 0x4800, 0x8400, 0x0300, 0x0300, 0x8400],
    &[0x1000; 8],
    &[0xff00, 0, 0, 0, 0, 0, 0, 0],
    &[0xff00, 0x1000, 0x1000, 0x1000, 0x1000, 0x1000, 0x1000, 0x1000],
    &[
        0x2000, 0x4000, 0x8000, 0x0001, 0x0002, 0x0004, 0x0008, 0x0010, 0x0020, 0x0040, 0x0080, 0x0100,
        0x0200, 0x0400, 0x0800, 0x1000,
    ],
    &[
        0x7000, 0xe000, 0xc001, 0x8003, 0x0007, 0x000e, 0x001c, 0x0038, 0x0070, 0x00e0, 0x01c0, 0x0380,
        0x0700, 0x0e00, 0x1c00, 0x3800,
    ],
    &[
        0x3000, 0x4800, 0x8400, 0x0201, 0x0102, 0x0084, 0x0048, 0x0030, 0x0030, 0x0048, 0x0084, 0x0102,
        0x0201, 0x8400, 0x4800, 0x3000,
    ],
    &[0x1000; 16],
    &[0xffff, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
    &[
        0xffff, 0x1000, 0x1000, 0x1000, 0x1000, 0x1000, 0x1000, 0x1000, 0x1000, 0x1000, 0x1000, 0x1000,
        0x1000, 0x1000, 0x1000, 0x1000,
    ],
];

/// The pattern or the lines of this number; the first one if there is none.
pub(super) fn rows(are_lines: bool, number: i16) -> Rows {
    let all: &[Rows] = if are_lines { &HATCHES } else { &PATTERNS };
    usize::try_from(number).ok().and_then(|number| all.get(number.checked_sub(1)?)).unwrap_or(&all[0])
}

/// Unbroken, long dashes, dots, dash and dot, dashes, dash and two dots: the dots of a line one after the other, from the highest bit
/// on.
const LINES: [u16; 6] = [0xffff, 0xfff0, 0xe0e0, 0xfe38, 0xff00, 0xf198];

/// What line this number is. 7 is one that the program tells itself.
pub(super) fn line(number: i16, own: u16) -> u16 {
    if number == 7 {
        return own;
    }
    usize::try_from(number)
        .ok()
        .and_then(|number| LINES.get(number.checked_sub(1)?))
        .copied()
        .unwrap_or(LINES[0])
}

/// How many dots of a line are drawn and how many are not, by turns; none for one that is unbroken. None if there is no line at all.
pub(super) fn dashes(line: u16) -> Option<Vec<f64>> {
    if line == 0 {
        return None;
    }
    // From where a dash begins, all round.
    let turn = (0..16).find(|&turn| {
        let bits = line.rotate_left(turn);
        bits & 0x8000 != 0 && bits & 1 == 0
    });
    let Some(turn) = turn else { return Some(Vec::new()) };
    let (mut bits, mut left) = (line.rotate_left(turn), 16);
    let mut out = Vec::new();
    while left > 0 {
        let is_drawn = out.len() % 2 == 0;
        let len = if is_drawn { bits.leading_ones() } else { bits.leading_zeros().min(left) };
        out.push(f64::from(len));
        bits = bits.checked_shl(len).unwrap_or(0);
        left -= len;
    }
    Some(out)
}

/// The colours of the first 16 pens.
const PENS: [[u16; 3]; 16] = [
    [1000, 1000, 1000],
    [0, 0, 0],
    [1000, 0, 0],
    [0, 1000, 0],
    [0, 0, 1000],
    [0, 1000, 1000],
    [1000, 1000, 0],
    [1000, 0, 1000],
    [752, 752, 752],
    [501, 501, 501],
    [713, 0, 0],
    [0, 713, 0],
    [0, 0, 713],
    [0, 713, 713],
    [713, 713, 0],
    [713, 0, 713],
];

/// What a pen is until a program says otherwise.
pub(super) fn pen(number: usize) -> Dot {
    PENS.get(number).map_or(BLACK, |&parts| color(parts.map(|part| part as i16)))
}

/// A colour of three parts, each of so many thousandths.
pub(super) fn color(parts: [i16; 3]) -> Dot {
    let [r, g, b] = parts.map(|part| (i32::from(part.clamp(0, 1000)) * 255 / 1000) as u8);
    [r, g, b, 255]
}

/// The pen for what is in the planes of a bitmap or a screen: the first plane is the lowest bit. All of them together are black, and
/// of 16 the second half is that of the darker ones.
pub(super) fn pen_in_planes(number: usize, planes: usize) -> usize {
    const FOUR: [usize; 4] = [0, 2, 3, 1];
    const EIGHT: [usize; 8] = [0, 2, 3, 6, 4, 7, 5, 1];
    const SIXTEEN: [usize; 16] = [0, 2, 3, 6, 4, 7, 5, 8, 9, 10, 11, 14, 12, 15, 13, 1];
    let known: &[usize] = match planes {
        1 => &[0, 1],
        2 => &FOUR,
        3 => &EIGHT,
        _ => &SIXTEEN,
    };
    // Of 256 the last one is black too, and what is between is only told with its colours.
    match known.get(number) {
        _ if planes > 4 && number + 1 == 1 << planes.min(8) => 1,
        Some(&pen) if planes <= 4 || number != 15 => pen,
        _ => number,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines_are_broken_where_their_bits_are() {
        assert_eq!(dashes(LINES[0]), Some(vec![]));
        assert_eq!(dashes(LINES[1]), Some(vec![12.0, 4.0]));
        assert_eq!(dashes(LINES[2]), Some(vec![3.0, 5.0, 3.0, 5.0]));
        assert_eq!(dashes(LINES[3]), Some(vec![7.0, 3.0, 3.0, 3.0]));
        assert_eq!(dashes(LINES[5]), Some(vec![4.0, 3.0, 2.0, 2.0, 2.0, 3.0]));
        assert_eq!(dashes(0x0ff0), Some(vec![8.0, 8.0]));
        assert_eq!(dashes(0x8001), Some(vec![2.0, 14.0]));
        assert_eq!(dashes(0), None);
        assert_eq!((line(7, 0x1234), line(0, 0), line(99, 0), line(3, 0)), (0x1234, 0xffff, 0xffff, 0xe0e0));
    }

    #[test]
    fn a_pattern_that_is_not_there_is_the_first() {
        assert_eq!(rows(false, 0), PATTERNS[0]);
        assert_eq!(rows(false, 25), PATTERNS[0]);
        assert_eq!(rows(true, -5), HATCHES[0]);
        assert_eq!(rows(true, 12), HATCHES[11]);
        assert!(PATTERNS.iter().chain(&HATCHES).all(|rows| matches!(rows.len(), 8 | 16)));
    }

    #[test]
    fn planes_tell_a_pen() {
        assert_eq!([0, 1, 2, 3].map(|number| pen_in_planes(number, 2)), [0, 2, 3, 1]);
        assert_eq!([7, 8, 15].map(|number| pen_in_planes(number, 4)), [8, 9, 1]);
        assert_eq!([0, 15, 255].map(|number| pen_in_planes(number, 8)), [0, 15, 1]);
        assert_eq!((pen(8), pen(300)), ([191, 191, 191, 255], BLACK));
    }
}
