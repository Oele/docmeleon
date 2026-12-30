//! The lines of a text, and the signs in them.

use docmeleon_core::{Budget, Error};

use crate::file::{bytes, u16_at, u32_at};
use crate::looks::State;

/// What is before the lines of a text: of a chapter, and of every other.
pub(crate) const CHAPTER_HEAD: usize = 32;
pub(crate) const OTHER_HEAD: usize = 98;

/// A line is longer than a byte can say.
const LONG: u16 = 0x8000;
const LOOK: u16 = 0x0010;
const STATE: u16 = 0x0020;
/// The last bytes of the line's text are none; how many, stands behind it.
const LEFT_OVER: u16 = 0x0004;
/// What the bits of a line say it has before its text, in this order, and how long each is.
const PARTS: [(u16, usize); 13] = [
    (0x4000, 12),
    (0x2000, 1),
    (0x1000, 1),
    (0x0800, 1),
    (0x0400, 1),
    (0x0200, 2),
    (0x0100, 2),
    (0x0080, 2),
    (0x0040, 2),
    (STATE, 4),
    (LOOK, 8),
    (0x0008, 2),
    (LEFT_OVER, 0),
];
const UNKNOWN: u16 = 0x0003;

/// The signs in a text that are no letters. Those from 0x80 to 0x9f that are not here turn a look on or off.
pub(crate) mod sign {
    pub(crate) const HIDDEN_LABEL_END: u8 = 0x8d;
    /// The text that a variable stands for ends.
    pub(crate) const VARIABLE_END: u8 = 0x96;
    pub(crate) const NEW_LINE: u8 = 0x98;
    pub(crate) const SOFT_HYPHEN: u8 = 0xa0;
    pub(crate) const HARD_SPACE: u8 = 0xa1;
    pub(crate) const TAB: u8 = 0xa7;
    pub(crate) const PARAGRAPH_END: u8 = 0xa8;
    pub(crate) const NEW_COLUMN: u8 = 0xa9;
    pub(crate) const NEW_PAGE: u8 = 0xaa;
    pub(crate) const PARAGRAPH: u8 = 0xab;
    pub(crate) const NUMBERED_PARAGRAPH: u8 = 0xac;
    pub(crate) const HYPHEN: u8 = 0xae;
    pub(crate) const SIZE: u8 = 0xb2;
    pub(crate) const LETTER: u8 = 0xb3;
    pub(crate) const FONT: u8 = 0xc1;
    pub(crate) const RULER: u8 = 0xc6;
    /// The paragraph ends, and the next one has a number.
    pub(crate) const NUMBER_NEXT: u8 = 0xc7;
    pub(crate) const LOOK: u8 = 0xca;
    pub(crate) const HEADER: u8 = 0xd0;
    pub(crate) const FOOTER: u8 = 0xd1;
    pub(crate) const REMARK: u8 = 0xd2;
    pub(crate) const FOOTNOTE: u8 = 0xd3;
    pub(crate) const FOR_CONTENTS: u8 = 0xd4;
    pub(crate) const ENDNOTE: u8 = 0xd5;
    pub(crate) const FRAME: u8 = 0xd9;
    pub(crate) const OTHER_FRAME: u8 = 0xda;
    pub(crate) const PICTURE: u8 = 0xdc;
    pub(crate) const TARGET: u8 = 0xe1;
    pub(crate) const REFERENCE: u8 = 0xe2;
    pub(crate) const VARIABLE: u8 = 0xe4;
    pub(crate) const ENTRY: u8 = 0xe5;
    pub(crate) const SPACING: u8 = 0xe8;
    /// Of these nothing is known but that a number of two or four bytes follows.
    pub(crate) const WITH_NUMBER: [u8; 4] = [0xcb, 0xcd, 0xd6, 0xd7];
    pub(crate) const WITH_LONG_NUMBER: u8 = 0xe9;
}

/// A line as it stood on the screen. A paragraph has one or more.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Line<'a> {
    /// The looks at its start, if it says them.
    pub(crate) state: Option<u32>,
    /// The font, the size and the room from line to line, if it says them.
    pub(crate) look: Option<(u16, u16, i32)>,
    pub(crate) text: &'a [u8],
}

/// The lines of a text, and whether they have an end.
pub(crate) struct Lines<'a> {
    rest: &'a [u8],
    pub(crate) is_whole: bool,
}

impl<'a> Lines<'a> {
    pub(crate) fn new(piece: &'a [u8], head: usize) -> Lines<'a> {
        Lines { rest: piece.get(head..).unwrap_or_default(), is_whole: false }
    }

    fn line(&mut self) -> Option<Line<'a>> {
        let bits = u16_at(self.rest, 0)?;
        let (len, mut at) = match bits & LONG {
            0 => (usize::from(*self.rest.get(2)?), 3),
            _ => (usize::from(u16_at(self.rest, 2)?), 4),
        };
        if bits == 0 && len == 0xff {
            self.is_whole = true;
            return None;
        }
        if bits & UNKNOWN != 0 {
            return None;
        }
        let mut line = Line::default();
        for (bit, len) in PARTS {
            if bits & bit == 0 {
                continue;
            }
            match bit {
                STATE => line.state = Some(u32_at(self.rest, at)?),
                LOOK => {
                    let spacing = i32::from_be_bytes(bytes(self.rest, at + 4)?);
                    line.look = Some((u16_at(self.rest, at)?, u16_at(self.rest, at + 2)?, spacing));
                }
                _ => {}
            }
            at += len;
        }
        line.text = self.rest.get(at..at + len)?;
        at += len;
        if bits & LEFT_OVER != 0 {
            let none = usize::from(u16_at(self.rest, at)?);
            line.text = &line.text[..len.saturating_sub(none)];
            at += 2;
        }
        self.rest = &self.rest[at..];
        Some(line)
    }
}

impl<'a> Iterator for Lines<'a> {
    type Item = Line<'a>;

    fn next(&mut self) -> Option<Line<'a>> {
        self.line()
    }
}

/// A piece of a line.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Piece<'a> {
    /// Letters; zero is a space.
    Letters(&'a [u8]),
    /// A letter of the higher half of the font.
    High(u8),
    /// A sign with its number, if it has one.
    Sign(u8, u32),
}

/// The first piece of a line, and the rest.
pub(crate) fn piece(text: &[u8]) -> Option<(Piece<'_>, &[u8])> {
    let (&first, rest) = text.split_first()?;
    let len = text.iter().position(|byte| *byte >= 0x80).unwrap_or(text.len());
    if len > 0 {
        let (letters, rest) = text.split_at(len);
        return Some((Piece::Letters(letters), rest));
    }
    use sign::*;
    let len = match first {
        SIZE | LETTER => 1,
        FONT | RULER | NUMBER_NEXT | LOOK | HEADER..=ENDNOTE | FRAME | OTHER_FRAME | PICTURE => 2,
        TARGET | REFERENCE | VARIABLE | ENTRY => 2,
        SPACING | WITH_LONG_NUMBER => 4,
        _ if WITH_NUMBER.contains(&first) => 2,
        _ => 0,
    };
    let (number, rest) = rest.split_at(len.min(rest.len()));
    let number = number.iter().fold(0, |number, &byte| number << 8 | u32::from(byte));
    Some((if first == LETTER { Piece::High(number as u8) } else { Piece::Sign(first, number) }, rest))
}

/// How many letters each font and size has in the text of a chapter.
pub(crate) fn count(
    piece_of_text: &[u8],
    counts: &mut Vec<((u16, u16), usize)>,
    budget: &mut Budget,
) -> Result<(), Error> {
    let mut state = State::default();
    budget.work(piece_of_text.len())?;
    for line in Lines::new(piece_of_text, CHAPTER_HEAD) {
        state.start(&line);
        let mut text = line.text;
        while let Some((next, rest)) = piece(text) {
            text = rest;
            let letters = match next {
                Piece::Letters(letters) => letters.len(),
                Piece::High(_) => 1,
                Piece::Sign(sign, number) => {
                    state.sign(sign, number);
                    continue;
                }
            };
            let look = (state.font, state.size);
            budget.work(counts.len())?;
            match counts.iter_mut().find(|count| count.0 == look) {
                Some(count) => count.1 += letters,
                None => {
                    budget.memory(16)?;
                    counts.push((look, letters));
                }
            }
        }
    }
    Ok(())
}
