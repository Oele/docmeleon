//! What letters and paragraphs look like: elements of two arrays, which runs of the text point to.

use docmeleon_core::{Color, How, Length, Losses, Place, Rgb, Unit, What};
use docmeleon_text::{
    Alignment, Border, BorderKind, Borders, Capitals, CharProps, LineSpacing, Lines, ParaProps, Position,
    Sides, Strike, TabKind, TabLeader, TabStop, Underline,
};

use crate::file::word;
use crate::fonts;

/// Most lengths are in eighths of a point.
pub(crate) const EIGHTH: Unit = Unit::per_inch(72 * 8);

/// The length of an element for letters, and that of one for paragraphs before its tab stops.
pub(crate) const CHARS: usize = 38;
pub(crate) const PARAS: usize = 72;

/// A length in eighths of a point.
pub(crate) fn eighths(element: &[u8], at: usize) -> Length {
    Length::new(i64::from(word(element, at)), EIGHTH)
}

/// Letters.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Chars {
    /// The place of its style in the list of styles.
    pub(crate) style: u16,
    pub(crate) props: CharProps,
    /// The number of the font, and whether it has signs in place of letters.
    pub(crate) font: u16,
    pub(crate) has_signs: bool,
    /// Something of it is not in `props`.
    pub(crate) is_less: bool,
    /// The font is another one.
    pub(crate) is_other_font: bool,
}

impl Chars {
    pub(crate) fn of(element: &[u8]) -> Chars {
        let font = word(element, 5);
        let name = fonts::name(font);
        let byte = |at: usize| element.get(at).copied().unwrap_or_default();
        let bits = byte(10);
        let has = |bit: u8| Some(bits & bit != 0);
        let more = word(element, 19);
        // 256ths of a point; a word for the whole points stands behind a byte for the rest.
        let size = (i64::from(word(element, 8)) << 8) + i64::from(byte(7));
        // It is told in 256ths of the size.
        let spread = i64::from(word(element, 15).cast_signed());
        let props = CharProps {
            font: Some(name.name.into()),
            size: Some(Length::new(size, Unit::per_inch(72 * 256))).filter(|&size| size > Length::ZERO),
            bold: has(0x20),
            italic: has(0x10),
            underline: Some(if bits & 0x01 != 0 { Underline::Single } else { Underline::None }),
            strike: Some(if bits & 0x02 != 0 { Strike::Single } else { Strike::None }),
            outline: has(0x40),
            capitals: Some(match more {
                _ if more & 0x1000 != 0 => Capitals::All,
                _ if more & 0x0800 != 0 => Capitals::Small,
                _ => Capitals::None,
            }),
            hidden: Some(more & 0x0400 != 0),
            color: Some(match color(element, 11, byte(21)) {
                // Letters are black if nothing is said.
                Color::Rgb(Rgb::BLACK) => Color::Auto,
                color => color,
            }),
            background: Some(if more & 0x0100 != 0 { color(element, 24, byte(28)) } else { Color::Auto }),
            position: Some(match bits & 0x0c {
                0x08 => Position::Super,
                0x04 => Position::Sub,
                _ => Position::Normal,
            }),
            spacing: Some(Length::new(size * spread, Unit::per_inch(72 * 256 * 256))),
            ..CharProps::default()
        };
        // A frame, a button, a mark of a change; letters that are wider, narrower, heavier or lighter than those of the font.
        let is_plain = |share: u8| (90..=110).contains(&share) || share == 0;
        let is_less = more & 0xc200 != 0 || !is_plain(byte(17)) || !is_plain(byte(18));
        Chars {
            style: word(element, 3),
            props,
            font,
            has_signs: name.has_signs,
            is_less,
            is_other_font: name.is_other,
        }
    }
}

/// Paragraphs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Paras {
    pub(crate) style: u16,
    pub(crate) props: ParaProps,
    /// It starts in the next column.
    pub(crate) starts_column: bool,
    /// How far tab stops are apart after its own ones.
    pub(crate) every: Length,
    /// The letter that stands at tab stops for numbers.
    pub(crate) anchor: Option<u8>,
    pub(crate) is_less: bool,
}

impl Paras {
    pub(crate) fn of(element: &[u8]) -> Paras {
        let bits = word(element, 11);
        let byte = |at: usize| element.get(at).copied().unwrap_or_default();
        let (left, first) = (eighths(element, 13), eighths(element, 17));
        let leading = eighths(element, 21);
        let edges = word(element, 5);
        let tabs = element.get(PARAS..).unwrap_or_default().as_chunks().0.iter().take(usize::from(byte(31)));
        let anchor = tabs.clone().find(|tab| tab[2] & 3 == 3).map(|tab| tab[6]);
        let props = ParaProps {
            alignment: Some(match bits >> 14 {
                0 => Alignment::Left,
                1 => Alignment::Right,
                2 => Alignment::Center,
                _ => Alignment::Justify,
            }),
            left: Some(left),
            right: Some(eighths(element, 15)),
            first_line: Some(first - left),
            above: Some(eighths(element, 23)),
            below: Some(eighths(element, 25)),
            line_spacing: Some(match word(element, 19) {
                _ if leading > Length::ZERO => LineSpacing::Exactly(leading),
                0 => LineSpacing::default(),
                share => LineSpacing::Multiple(Lines::new(share.into(), 256)),
            }),
            tabs: Some(tabs.flat_map(stops).collect()),
            keep_with_next: Some(bits & 0x2000 != 0),
            keep_together: Some(bits & 0x1000 != 0),
            widow_control: Some(bits & 0x0010 != 0),
            hyphenation: Some(bits & 0x0800 != 0),
            borders: Some(borders(element, edges)),
            background: Some(color(element, 27, byte(36))),
            ..ParaProps::default()
        };
        // A shadow, a number before it, a first letter over more than one line, lines that may not part.
        let is_less = edges & 0x0200 != 0 || bits & 0x05e0 != 0 || word(element, 45) != 0;
        Paras {
            style: word(element, 3),
            props,
            starts_column: bits & 0x0200 != 0,
            every: eighths(element, 41),
            anchor,
            is_less,
        }
    }
}

/// A tab stop, and before it a line from top to bottom if it has one.
fn stops(tab: &[u8; 8]) -> impl Iterator<Item = TabStop> {
    let (position, bits) = (eighths(tab, 0), tab[2]);
    let line = (tab[4] > 0).then(|| TabStop {
        position: (position - Length::new(tab[5].into(), EIGHTH)).max(Length::ZERO),
        kind: TabKind::Bar,
        leader: TabLeader::None,
    });
    let stop = TabStop {
        position,
        kind: match bits & 3 {
            0 => TabKind::Left,
            1 => TabKind::Center,
            2 => TabKind::Right,
            _ => TabKind::Decimal,
        },
        leader: match bits >> 2 & 7 {
            1 => TabLeader::Dots,
            2 => TabLeader::Line,
            3 => TabLeader::MiddleDots,
            _ => TabLeader::None,
        },
    };
    line.filter(|line| line.position < stop.position).into_iter().chain([stop])
}

fn borders(element: &[u8], bits: u16) -> Borders {
    let width = Length::new(element.get(32).copied().unwrap_or_default().into(), EIGHTH);
    let screen = element.get(35).copied().unwrap_or_default();
    let line = |bit: u16| {
        (bits & bit != 0 && width > Length::ZERO).then(|| Border {
            kind: if bits & 0x0800 != 0 { BorderKind::Double } else { BorderKind::Single },
            width,
            color: match color(element, 7, screen) {
                Color::Rgb(Rgb::BLACK) => Color::Auto,
                color => color,
            },
        })
    };
    let sides = Sides { left: line(0x8000), top: line(0x4000), right: line(0x2000), bottom: line(0x1000) };
    let room = Length::new(element.get(33).copied().unwrap_or_default().into(), EIGHTH);
    let room = Sides { left: room, top: room, right: room, bottom: room };
    if sides == Sides::default() {
        return Borders::default();
    }
    Borders { sides, between: line(0x0400), room }
}

/// How much of a color a screen leaves: 25 is all, and each one more a 64th less. The lower ones are patterns.
fn share(screen: u8) -> u16 {
    match screen & 0x7f {
        screen @ 25..=89 => 89 - u16::from(screen),
        _ => 64,
    }
}

/// A color of four bytes, with some of the paper between it. [`Color::Auto`] if it is all paper.
fn color(element: &[u8], at: usize, screen: u8) -> Color {
    let Some(&[first, how, green, blue]) = element.get(at..).and_then(|rest| rest.first_chunk()) else {
        return Color::Auto;
    };
    let full = match how {
        0 => indexed(first),
        1 => [first; 3],
        3 => [first, green, blue].map(|ink| 255 - ink),
        0x80 => [first, green, blue],
        _ => return Color::Auto,
    };
    match share(screen) {
        0 => Color::Auto,
        share => Color::Rgb(Rgb::from_bytes(
            full.map(|part| ((u16::from(part) * share + 255 * (64 - share) + 32) / 64) as u8),
        )),
    }
}

/// The colors that have a number: 16 of the first screens with colors, 16 grays, and from 0x28 on each mix of six steps.
pub(crate) fn indexed(number: u8) -> [u8; 3] {
    let is_light = if number & 8 != 0 { 85 } else { 0 };
    match number {
        6 => [170, 85, 0],
        0..16 => [4, 2, 1].map(|bit| if number & bit != 0 { 170 + is_light } else { is_light }),
        16..32 => [(number - 16) * 17; 3],
        32..40 => [0; 3],
        _ => {
            let mix = number - 40;
            [mix / 36, mix / 6 % 6, mix % 6].map(|step| step * 51)
        }
    }
}

/// Tells what of some letters is not in the document.
pub(crate) fn tell(chars: &Chars, losses: &mut Losses) {
    if chars.is_less {
        losses.add(What::CharacterFormat, How::Dropped, Place::Document);
    }
    if chars.is_other_font {
        losses.add(What::Font, How::Replaced, Place::Document);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colors_by_number() {
        let all = [0, 1, 4, 6, 7, 8, 12, 15, 16, 31, 40, 41, 255].map(indexed);
        let expected = [
            [0, 0, 0],
            [0, 0, 170],
            [170, 0, 0],
            [170, 85, 0],
            [170, 170, 170],
            [85, 85, 85],
            [255, 85, 85],
            [255, 255, 255],
            [0, 0, 0],
            [255, 255, 255],
            [0, 0, 0],
            [0, 0, 51],
            [255, 255, 255],
        ];
        assert_eq!(all, expected);
        assert_eq!(color(&[0, 0, 0, 0], 0, 57), Color::Rgb(Rgb::from_bytes([128; 3])));
        assert_eq!(color(&[0, 0, 0, 0], 0, 89), Color::Auto);
        assert_eq!(color(&[1, 0x80, 2, 3], 0, 25), Color::Rgb(Rgb::from_bytes([1, 2, 3])));
    }
}
