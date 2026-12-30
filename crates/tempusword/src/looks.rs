//! What letters look like.

use docmeleon_core::{Color, Length, Rgb, Unit};
use docmeleon_text::{Capitals, CharProps, Position, Underline};

use crate::fonts::Face;

/// What the text is set in: dots of the screen.
pub(crate) const DOT: Unit = Unit::per_inch(90);
const WHITE: Color = Color::Rgb(Rgb::from_bytes([0xff; 3]));
const BLACK: Color = Color::Rgb(Rgb::from_bytes([0; 3]));
/// Light letters, and what is behind shaded ones.
const GREY: Color = Color::Rgb(Rgb::from_bytes([0x80; 3]));
const SHADE: Color = Color::Rgb(Rgb::from_bytes([0xd0; 3]));

/// What the codes say of letters.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub(crate) struct Look {
    /// The number of the font.
    pub font: u8,
    /// A bit for each of the codes 40, 42, … 4e.
    on: u8,
    /// How many lines are below.
    lines: u8,
    /// 57 for large letters, 58 for small ones.
    scale: u8,
    /// 5a for those above the line, 5b for those below it.
    script: u8,
    /// How many dots they are higher.
    pub raised: i16,
    /// How many dots there are more behind them.
    pub gap: i16,
    pub is_hidden: bool,
    /// Whether they are an entry of the index.
    pub is_indexed: bool,
}

const BOLD: u8 = 0;
const WIDE: u8 = 1;
const ITALIC: u8 = 2;
const LIGHT: u8 = 3;
const INVERSE: u8 = 4;
const OUTLINED: u8 = 5;
const SHADOW: u8 = 6;
const SHADED: u8 = 7;

impl Look {
    /// Takes a short code. False if it is none for letters.
    pub(crate) fn take(&mut self, code: u8) -> bool {
        match code {
            0x20..=0x3f => self.font = code - 0x20,
            0x40..=0x4f => {
                let bit = 1 << ((code - 0x40) / 2);
                self.on = if code.is_multiple_of(2) { self.on | bit } else { self.on & !bit };
            }
            0x54 | 0x55 => self.lines = code - 0x53,
            0x56 => self.lines = 0,
            0x57 | 0x58 => self.scale = code,
            0x59 => self.scale = 0,
            0x5a | 0x5b => self.script = code,
            0x5c => self.script = 0,
            0x60 => self.is_hidden = true,
            0x61 | 0x62 => self.is_indexed = code == 0x62,
            0x5d => self.raised = self.raised.saturating_add(1),
            0x5e => self.raised = self.raised.saturating_sub(1),
            _ => return false,
        }
        true
    }

    /// What the next line begins with.
    pub(crate) fn of_next_line(self) -> Look {
        Look { is_hidden: self.is_hidden, ..Look::default() }
    }

    /// The same with so many dots more behind the letters.
    pub(crate) fn with_gap(self, gap: i16) -> Look {
        Look { gap, ..self }
    }

    /// The same without lines below.
    pub(crate) fn not_underlined(self) -> Look {
        Look { lines: 0, ..self }
    }

    /// The same, black on white.
    pub(crate) fn not_inverse(self) -> Look {
        Look { on: self.on & !(1 << INVERSE), ..self }
    }

    pub(crate) fn is_underlined(&self) -> bool {
        self.lines > 0
    }

    fn is(&self, bit: u8) -> bool {
        self.on & 1 << bit != 0
    }

    /// Whether the letters are large in one way only, small, or something else that cannot be kept as it is.
    pub(crate) fn is_near(&self) -> bool {
        self.is(WIDE) != (self.scale == 0x57) || self.scale == 0x58 || self.is(LIGHT) || self.is(SHADED)
    }

    /// How large the letters of a font are with it.
    fn size(&self, face: &Face) -> Length {
        let size = Length::points(face.size.into());
        match (self.is(WIDE), self.scale) {
            (true, 0x57) => size.scaled(2, 1),
            (true, 0x58) => size,
            (_, 0x58) => size.scaled(3, 4),
            (false, 0x57) | (true, _) => size.scaled(3, 2),
            _ => size,
        }
    }

    /// How wide a letter is that is as wide as most, in dots.
    pub(crate) fn width(&self, face: &Face) -> i32 {
        self.size(face).in_units(DOT) as i32 / 2 + i32::from(self.gap)
    }

    /// How far lines of a font are apart, in dots.
    pub(crate) fn height(&self, face: &Face) -> u16 {
        (self.size(face).in_units(DOT) * 32).div_euclid(25).clamp(0, 1000) as u16
    }

    /// What a document says of such letters, with everything that they may not have.
    pub(crate) fn props(&self, face: &Face) -> CharProps {
        let position = match (self.script, self.raised) {
            (0x5a, _) => Position::Super,
            (0x5b, _) => Position::Sub,
            (_, 0) => Position::Normal,
            (_, dots) => Position::Raised(Length::new(dots.into(), DOT)),
        };
        CharProps {
            font: Some(face.family.clone()),
            size: Some(self.size(face)),
            bold: Some(self.is(BOLD) || face.is_bold),
            italic: Some(self.is(ITALIC) || face.is_italic),
            underline: Some([Underline::None, Underline::Single, Underline::Double][usize::from(self.lines)]),
            outline: Some(self.is(OUTLINED)),
            shadow: Some(self.is(SHADOW)),
            capitals: Some(if face.has_small_capitals { Capitals::Small } else { Capitals::None }),
            hidden: Some(self.is_hidden),
            color: Some(match (self.is(INVERSE), self.is(LIGHT)) {
                (true, _) => WHITE,
                (_, true) => GREY,
                _ => Color::Auto,
            }),
            background: Some(match (self.is(INVERSE), self.is(SHADED)) {
                (true, _) => BLACK,
                (_, true) => SHADE,
                _ => Color::Auto,
            }),
            position: Some(position),
            spacing: Some(Length::new(self.gap.into(), DOT)),
            ..CharProps::default()
        }
    }
}
