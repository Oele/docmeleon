//! How letters and paragraphs look.

use docmeleon_core::{Color, Length, Rgb, Unit};
use docmeleon_packing::mac_font;
use docmeleon_text::{
    Alignment, CharProps, Font, FontFamily, LineSpacing, Lines, ParaProps, Position, TabKind, TabStop,
    Underline,
};

use crate::file::Ruler;

/// The font of the system of the Apple IIgs, which no other computer has: Helvetica, made fit for its screen. The numbers 0 and 1 mean the same there. Other fonts have the
/// numbers that they have on a Macintosh.
const SHASTON: u16 = 0xfffe;
const CHICAGO: u16 = 0xfffd;
/// Across there are so many dots in an inch.
pub(crate) const ACROSS: Unit = Unit::per_inch(80);

/// The colours that a screen of 640 dots has if nobody changed them: each is a number from 0 to 15 for red, green and blue.
const USUAL: [u16; 8] = [0x000, 0xf00, 0x0f0, 0xfff, 0x000, 0x00f, 0xff0, 0xfff];
/// What they look like there: two dots of these beside each other make one of sixteen.
const MIXED: [u16; 16] = [
    0x000, 0x008, 0x880, 0x888, 0x800, 0x808, 0xf80, 0xf88, 0x080, 0x088, 0x8f0, 0x8f8, 0x888, 0x88f, 0xff8,
    0xfff,
];

/// Whether the colours of a file are those that we know.
pub(crate) fn has_usual_colors(colors: &[u16; 16]) -> bool {
    colors.iter().zip(USUAL.iter().cycle()).all(|(color, usual)| color & 0xfff == *usual)
}

/// How letters look.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub(crate) struct Look {
    pub(crate) font: u16,
    pub(crate) style: u8,
    pub(crate) size: u8,
    pub(crate) color: u8,
}

impl Look {
    /// Of a paragraph's first letter.
    pub(crate) fn of(head: &[u8]) -> Look {
        let byte = |at: usize| head.get(at).copied().unwrap_or(0);
        Look { font: u16::from_le_bytes([byte(0), byte(1)]), style: byte(2), size: byte(3), color: byte(4) }
    }

    /// All that it says. The second value is whether the name of the font is known.
    pub(crate) fn props(&self) -> (CharProps, bool) {
        let has = |bit: u8| self.style & bit != 0;
        let (name, is_known) = match self.font {
            0 | 1 | SHASTON => ("Shaston", true),
            CHICAGO => ("Chicago", true),
            number => mac_font::name(number).map_or(("Geneva", false), |name| (name, true)),
        };
        let props = CharProps {
            font: Some(name.into()),
            size: Some(Length::points(if self.size == 0 { 12 } else { self.size.into() })),
            bold: Some(has(1)),
            italic: Some(has(2)),
            underline: Some(if has(4) { Underline::Single } else { Underline::None }),
            outline: Some(has(8)),
            shadow: Some(has(0x10)),
            position: Some(match self.style >> 6 {
                0 => Position::Normal,
                2 => Position::Sub,
                _ => Position::Super,
            }),
            color: Some(match self.color {
                0 => Color::Auto,
                number => {
                    let color = MIXED[usize::from(number & 15)];
                    let part = |shift: u16| (color >> shift & 15) as u8 * 17;
                    Color::Rgb(Rgb::from_bytes([part(8), part(4), part(0)]))
                }
            }),
            ..CharProps::default()
        };
        (props, is_known)
    }
}

/// What is known of the fonts, for a computer that does not have them.
pub(crate) fn known_fonts(has_shaston: bool) -> Vec<Font> {
    let shaston = Font {
        name: "Shaston".into(),
        family: FontFamily::Swiss,
        is_fixed: Some(false),
        other: Some("Helvetica".into()),
    };
    has_shaston.then_some(shaston).into_iter().collect()
}

impl Ruler {
    /// What it says of paragraphs. All places are measured from those of the page.
    pub(crate) fn props(&self, page: &Ruler) -> ParaProps {
        const JUSTIFIED: u16 = 0x80;
        const RIGHT: u16 = 0x40;
        const CENTERED: u16 = 0x20;
        const WHOLE: u16 = 8;
        const TWO: u16 = 4;
        const ONE_AND_A_HALF: u16 = 2;
        let has = |bit: u16| self.bits & bit != 0;
        let place = |to: i16, from: i16| Length::new((i32::from(to) - i32::from(from)).into(), ACROSS);
        let mut tabs: Vec<TabStop> = self
            .tabs
            .iter()
            .map(|&(at, kind)| TabStop {
                position: place(at, page.left),
                kind: match kind {
                    0 => TabKind::Left,
                    1 => TabKind::Right,
                    _ => TabKind::Decimal,
                },
                ..TabStop::default()
            })
            .collect();
        tabs.sort_by_key(|stop| stop.position);
        ParaProps {
            alignment: Some(if has(JUSTIFIED) {
                Alignment::Justify
            } else if has(RIGHT) {
                Alignment::Right
            } else if has(CENTERED) {
                Alignment::Center
            } else {
                Alignment::Left
            }),
            left: Some(place(self.left, page.left)),
            first_line: Some(place(self.first, self.left)),
            right: Some(place(page.right, self.right)),
            line_spacing: Some(LineSpacing::Multiple(if has(TWO) {
                Lines::new(2, 1)
            } else if has(ONE_AND_A_HALF) {
                Lines::new(3, 2)
            } else {
                Lines::ONE
            })),
            keep_together: Some(has(WHOLE)),
            tabs: Some(tabs),
            ..ParaProps::default()
        }
    }
}
