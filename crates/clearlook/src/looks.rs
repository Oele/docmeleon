//! How letters look, by what a file says of them and by their styles.

use std::collections::HashMap;

use docmeleon_core::{Budget, Color, Error, How, Length, Rgb};
use docmeleon_text::{Alignment, CharProps, Position, Strike, Underline};

use crate::file::{Contents, Mark, long, word};

/// What marks are of.
pub(crate) mod kind {
    pub(crate) const FONT: u8 = 0x00;
    pub(crate) const COLOR: u8 = 0x02;
    pub(crate) const SIZE: u8 = 0x03;
    pub(crate) const CUT: u8 = 0x04;
    pub(crate) const POSITION: u8 = 0x05;
    pub(crate) const LINES: u8 = 0x06;
    pub(crate) const LANGUAGE: u8 = 0x07;
    pub(crate) const DISTANCE: u8 = 0x08;
    pub(crate) const LEADING: u8 = 0x09;
    pub(crate) const ALIGNMENT: u8 = 0x0a;
    pub(crate) const BREAK_IN_WORD: u8 = 0x20;
    pub(crate) const WIDTH: u8 = 0x30;
    pub(crate) const FIELD: u8 = 0x31;
    pub(crate) const FORMAT: u8 = 0x32;
    pub(crate) const OPTIONS: u8 = 0x34;
    pub(crate) const OBJECT: u8 = 0x35;
    pub(crate) const HEIGHT: u8 = 0x36;
    pub(crate) const VALUE: u8 = 0x39;
    pub(crate) const NOTE: u8 = 0x3a;
    pub(crate) const MARKING: u8 = 0x40;
    pub(crate) const PAGE: u8 = 0x50;
    pub(crate) const TAB: u8 = 0x51;
    pub(crate) const TAB_TEXT: u8 = 0x52;
    pub(crate) const INDENT: u8 = 0x53;
    pub(crate) const TAB_WAY: u8 = 0x54;
    pub(crate) const PICTURE: u8 = 0x80;
    pub(crate) const STYLE: u8 = 0x81;
}

/// The bits of the lines: under the letters, through them, only their outline, and not printed at all. The two others make lines
/// double or grey; which does which is not known.
const UNDER: u8 = 1;
const THROUGH: u8 = 2;
const OUTLINE: u8 = 4;
const HIDDEN: u8 = 8;
const OTHER_LINES: u8 = 0xf0;

/// What holds for a letter.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub(crate) struct Look {
    pub font: u16,
    /// In hundredths of a point.
    size: u32,
    /// How heavy and how wide its cut is, and whether it leans.
    cut: u32,
    position: u8,
    lines: u8,
    color: u32,
    alignment: u8,
    /// From line to line, in twentieths of a point; 0 where the program takes what the fonts want.
    pub distance: u32,
    /// Between two lines; 0 where the fonts say it.
    pub leading: u32,
    pub style: u32,
    /// Whether it is marked as data for another document.
    pub is_marked: bool,
}

impl Look {
    /// The font and the size that most letters of the text have.
    pub(crate) fn usual(contents: &Contents<'_>, budget: &mut Budget) -> Result<Look, Error> {
        let mut letters: HashMap<(u32, u16), usize> = HashMap::new();
        for cell in contents.areas.iter().take(1).flat_map(|area| area.rows.iter().flatten()) {
            let mut look = Look::default();
            for text in &cell.texts {
                let mut from = 0;
                let end = Mark { at: text.letters.len(), kind: kind::LANGUAGE, value: 0 };
                for mark in text.marks().chain([end]) {
                    let to = mark.at.clamp(from, text.letters.len());
                    if to > from && look.size > 0 {
                        budget.memory(size_of::<((u32, u16), usize)>())?;
                        *letters.entry((look.size, look.font)).or_default() += to - from;
                    }
                    from = to;
                    look.take(mark);
                }
            }
        }
        // The same always, also if two have as many.
        let usual = letters.into_iter().max_by_key(|&(look, count)| (count, look));
        let (size, font) = usual.map_or((1200, 0), |(look, _)| look);
        Ok(Look { size, font, ..Look::default() })
    }

    /// Takes a mark, if it is of letters or lines.
    pub(crate) fn take(&mut self, mark: Mark) -> bool {
        let value = mark.value;
        match mark.kind {
            kind::FONT => self.font = value as u16,
            kind::COLOR => self.color = value,
            kind::SIZE => self.size = value,
            kind::CUT => self.cut = value,
            kind::POSITION => self.position = value as u8,
            kind::LINES => self.lines = value as u8,
            kind::DISTANCE => self.distance = value,
            kind::LEADING => self.leading = value,
            kind::ALIGNMENT => self.alignment = value as u8,
            kind::MARKING => self.is_marked = value != 0,
            kind::STYLE => self.style = value,
            _ => return false,
        }
        true
    }

    /// The same with what a style says. That goes before what is said of the letters themselves.
    pub(crate) fn with(self, style: &Face) -> Look {
        Look {
            font: style.font.unwrap_or(self.font),
            size: style.size.unwrap_or(self.size),
            cut: style.cut.unwrap_or(self.cut),
            position: style.position.unwrap_or(self.position),
            lines: style.lines.unwrap_or(self.lines),
            color: style.color.unwrap_or(self.color),
            alignment: style.alignment.unwrap_or(self.alignment),
            is_marked: self.is_marked || style.is_marked,
            ..self
        }
    }

    /// Whether nothing of the text is to be seen.
    pub(crate) fn is_hidden(&self) -> bool {
        self.lines & HIDDEN != 0
    }

    /// Whether there is a line under it or through it.
    pub(crate) fn has_line(&self) -> bool {
        self.lines & (UNDER | THROUGH) != 0
    }

    pub(crate) fn alignment(&self) -> Alignment {
        match self.alignment {
            1 => Alignment::Center,
            2 => Alignment::Right,
            3 | 4 => Alignment::Justify,
            _ => Alignment::Left,
        }
    }

    /// Whether lines are filled with room between all letters, not only between words.
    pub(crate) fn is_spread(&self) -> bool {
        self.alignment == 3
    }

    pub(crate) fn size(&self) -> Length {
        let size = Length::points(1).scaled(self.size.into(), 100);
        // The program writes all capitals and small ones at four fifths of the size.
        if self.position == 1 { size.scaled(4, 5) } else { size }
    }

    /// What it is in the words of a document, all of it, with a font by this name.
    pub(crate) fn props(&self, font: &str) -> CharProps {
        let lines = |bit| self.lines & bit != 0;
        CharProps {
            font: Some(font.into()),
            size: Some(self.size()),
            // The lowest four bits say how heavy it is, 5 being usual.
            bold: Some(self.cut & 0xf >= 6),
            italic: Some(self.cut & 0x100 != 0),
            underline: Some(if lines(UNDER) { Underline::Single } else { Underline::None }),
            strike: Some(if lines(THROUGH) { Strike::Single } else { Strike::None }),
            outline: Some(lines(OUTLINE)),
            hidden: Some(self.is_hidden()),
            color: Some(match self.color {
                0 => Color::Auto,
                color => {
                    let [_, red, green, blue] = color.to_be_bytes();
                    Color::Rgb(Rgb::from_bytes([red, green, blue]))
                }
            }),
            position: Some(match self.position {
                2 | 3 => Position::Sub,
                4.. => Position::Super,
                _ => Position::Normal,
            }),
            ..CharProps::default()
        }
    }

    /// What a document does not have of it.
    pub(crate) fn lost(&self) -> Option<How> {
        let is_known_position = matches!(self.position, 0..=2 | 7);
        // Half bold, or narrow or wide.
        let is_known_cut = !matches!(self.cut & 0xf, 1..=4 | 6 | 8..) && matches!(self.cut >> 4 & 0xf, 0 | 5);
        let is_known = is_known_position && is_known_cut && self.lines & OTHER_LINES == 0;
        (!is_known).then_some(How::Approximated)
    }
}

/// What a style says of letters. It lets through what it is silent on.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Face {
    font: Option<u16>,
    size: Option<u32>,
    cut: Option<u32>,
    position: Option<u8>,
    lines: Option<u8>,
    color: Option<u32>,
    alignment: Option<u8>,
    is_marked: bool,
}

impl Face {
    pub(crate) fn font_or(&self, other: u16) -> u16 {
        self.font.unwrap_or(other)
    }

    pub(crate) fn alignment(&self) -> Option<u8> {
        self.alignment
    }

    /// Of all that would hold for letters what the style says.
    pub(crate) fn of(&self, all: &CharProps) -> CharProps {
        CharProps {
            font: all.font.clone().filter(|_| self.font.is_some()),
            size: all.size.filter(|_| self.size.is_some()),
            bold: all.bold.filter(|_| self.cut.is_some()),
            italic: all.italic.filter(|_| self.cut.is_some()),
            underline: all.underline.filter(|_| self.lines.is_some()),
            strike: all.strike.filter(|_| self.lines.is_some()),
            outline: all.outline.filter(|_| self.lines.is_some()),
            hidden: all.hidden.filter(|_| self.lines.is_some()),
            color: all.color.filter(|_| self.color.is_some()),
            position: all.position.filter(|_| self.position.is_some()),
            ..CharProps::default()
        }
    }
}

/// Where in a style its name is, and what it says.
const STYLE_NAME: usize = 4;
const STYLE_FACE: usize = 36;

/// What the entries of the lists stand for that the program shows for styles, as marks say it: cuts, lines, positions and alignments.
/// Of the lines the second and the last are known; the third is another line under the text.
const CUTS: [Option<u32>; 4] = [Some(0x55), Some(0x57), Some(0x155), Some(0x157)];
const LINES: [Option<u32>; 11] =
    [Some(0), Some(1), Some(0x11), None, None, None, None, None, None, None, Some(8)];
const POSITIONS: [Option<u32>; 8] = [Some(0), Some(1), Some(2), Some(3), Some(4), Some(5), Some(6), Some(7)];
const ALIGNMENTS: [Option<u32>; 5] = [Some(0), Some(1), Some(2), Some(3), Some(4)];

/// A style: its number, its name, what it says, and whether all of that is known.
pub(crate) fn style(bytes: &[u8]) -> (u32, &[u8], Face, bool) {
    let face = bytes.get(STYLE_FACE..).unwrap_or_default();
    let some = |value: u32| Some(value).filter(|&value| value != u32::MAX);
    let mut is_known = true;
    // By its place in a list, counted from 1.
    let mut one = |at: usize, list: &[Option<u32>]| -> Option<u32> {
        let place = word(face, at).checked_sub(1)?;
        let value = list.get(usize::from(place)).copied().flatten();
        is_known &= value.is_some();
        value
    };
    let said = Face {
        cut: one(4, &CUTS),
        lines: one(0x1e, &LINES).map(|lines| lines as u8),
        position: one(0x20, &POSITIONS).map(|position| position as u8),
        alignment: one(0x22, &ALIGNMENTS).map(|alignment| alignment as u8),
        font: Some(word(face, 0x1c)).filter(|&font| font != u16::MAX),
        size: Some(100 * u32::from(word(face, 0))).filter(|&size| size != 0),
        color: some(long(face, 8)),
        is_marked: some(long(face, 12)).is_some_and(|marking| marking != 0),
    };
    let name = bytes.get(STYLE_NAME..STYLE_FACE).unwrap_or_default();
    (long(bytes, 0), crate::file::name(name), said, is_known)
}
