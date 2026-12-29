//! Text in a picture.

use docmeleon_core::{Error, How};
use docmeleon_packing::{charset, mac_font};

use super::{Read, Reader, point};
use crate::bytes::Bytes;
use crate::draw::{Looks, Paint, Run, Stroke, Text};
use crate::image::{BLACK, WHITE};
use crate::letters;
use crate::shape::{Matrix, Point};

/// How text looks, and where the last one began: the next may be so far from there.
#[derive(Clone, Debug)]
pub(super) struct State {
    font: u16,
    /// What the picture calls some fonts.
    names: Vec<(u16, String)>,
    face: u8,
    mode: u16,
    size: u16,
    /// How much wider a space is, and every other character as a part of the size.
    space: f64,
    letter_space: f64,
    ratio: [f64; 2],
    at: Point,
}

impl Default for State {
    fn default() -> State {
        State {
            font: mac_font::CHICAGO,
            names: Vec::new(),
            face: 0,
            mode: 1,
            size: 0,
            space: 0.0,
            letter_space: 0.0,
            ratio: [1.0; 2],
            at: [0.0; 2],
        }
    }
}

const BOLD: u8 = 1;
const ITALIC: u8 = 2;
const UNDERLINE: u8 = 4;
const OUTLINE: u8 = 8;
const SHADOW: u8 = 0x10;
const NARROW: u8 = 0x20;
const WIDE: u8 = 0x40;

impl Reader<'_> {
    /// An operation about text.
    pub(super) fn words(&mut self, bytes: &mut Bytes<'_>, code: u16) -> Read {
        let Some(is_text) = self.take_words(bytes, code) else { return Ok(None) };
        if is_text {
            let Some(text) = bytes.byte().and_then(|len| bytes.take(len.into())) else { return Ok(None) };
            self.write(text)?;
        }
        Ok(Some(()))
    }

    /// Reads all but the text itself, and says whether that follows.
    fn take_words(&mut self, bytes: &mut Bytes<'_>, code: u16) -> Option<bool> {
        let state = &mut self.text;
        match code {
            0x03 => state.font = bytes.big()?,
            // In version 2 a byte fills it up to a word, which the next operation sees to.
            0x04 => state.face = bytes.byte()?,
            0x05 => state.mode = bytes.big()?,
            0x06 => state.space = bytes.big_fixed()?,
            0x0d => state.size = bytes.big()?,
            0x10 => {
                let (above, below) = (point(bytes)?, point(bytes)?);
                let part = |at: usize| {
                    let ratio = above[at] / below[at];
                    if ratio.is_finite() && ratio > 0.0 { ratio } else { 1.0 }
                };
                state.ratio = [part(0), part(1)];
            }
            0x16 => state.letter_space = f64::from(bytes.big_signed()?) / 4096.0,
            0x28 => {
                state.at = point(bytes)?;
                return Some(true);
            }
            0x29 | 0x2a => {
                state.at[usize::from(code - 0x29)] += f64::from(bytes.byte()?);
                return Some(true);
            }
            0x2b => {
                state.at = [state.at[0] + f64::from(bytes.byte()?), state.at[1] + f64::from(bytes.byte()?)];
                return Some(true);
            }
            0x2c => {
                let len = usize::from(bytes.big()?);
                let mut data = Bytes::new(bytes.take(len)?);
                let number = data.big()?;
                let name = data.byte().and_then(|len| data.take(len.into()))?;
                state.names.retain(|known| known.0 != number);
                // A picture has few of them.
                if state.names.len() < 256 {
                    state.names.push((number, charset::mac_roman_text(name)));
                }
            }
            0x2d => {
                let len = usize::from(bytes.big()?);
                let mut data = Bytes::new(bytes.take(len)?);
                let size = if state.size == 0 { 12 } else { state.size };
                state.letter_space = data.big_fixed()? / f64::from(size);
            }
            _ => {}
        }
        Some(false)
    }

    fn write(&mut self, text: &[u8]) -> Result<(), Error> {
        let state = self.text.clone();
        let named = state.names.iter().find(|known| known.0 == state.font).map(|known| known.1.as_str());
        let font = named.or_else(|| mac_font::name(state.font)).unwrap_or_else(|| {
            self.out.lose(How::Approximated);
            "Geneva"
        });
        let has_signs = mac_font::number(font).is_some_and(|(number, _)| mac_font::has_signs(number));
        // A Return shows nothing, a tab is like a space.
        let shown = text.iter().filter(|&&byte| byte != b'\r');
        let text: String = shown
            .map(|&byte| {
                let c = match byte {
                    0 | b'\t' => ' ',
                    _ if has_signs => letters::sign(font, byte, self.out),
                    _ => charset::mac_roman_text(&[byte]).chars().next().unwrap_or(' '),
                };
                if c.is_control() { ' ' } else { c }
            })
            .collect();
        let size = f64::from(if state.size == 0 { 12 } else { state.size });
        let (fore, back) = (Paint::Color(self.fore), Paint::Color(self.back));
        let fill = match state.mode {
            // The box around it, which these fill, takes the widths of the letters: only the letters are here.
            0 | 4 => {
                if self.back != WHITE || state.mode == 4 {
                    self.out.lose(How::Approximated);
                }
                if state.mode == 0 { fore } else { back }
            }
            1 | 9 | 36 => fore,
            3 | 11 => back,
            49 => Paint::Color([0, 1, 2, 3].map(|at| (self.fore[at] >> 1) + (self.back[at] >> 1) + 1)),
            _ => {
                self.out.lose(How::Approximated);
                fore
            }
        };
        let has = |face: u8| state.face & face != 0;
        if has(SHADOW) {
            self.out.lose(How::Approximated);
        }
        let is_hollow = has(OUTLINE) || has(SHADOW);
        let outline =
            Stroke { paint: fill, width: size / 24.0, dashes: Vec::new(), cap: "butt", join: "round" };
        let wider = f64::from(i8::from(has(WIDE)) - i8::from(has(NARROW)) + i8::from(is_hollow));
        let letter_space = state.letter_space * size + wider;
        let moved = self.moved();
        let at = moved.at(state.at);
        let [across, down] = state.ratio;
        let matrix = if state.ratio == [1.0; 2] {
            Matrix::SAME
        } else {
            Matrix([across, 0.0, 0.0, down, at[0] * (1.0 - across), at[1] * (1.0 - down)])
        };
        let looks = Looks {
            font: font.to_owned(),
            size,
            fill: if is_hollow {
                Paint::Color(if self.back == BLACK { WHITE } else { self.back })
            } else {
                fill
            },
            outline: is_hollow.then_some(outline),
            is_bold: has(BOLD),
            is_italic: has(ITALIC),
            is_underlined: has(UNDERLINE),
            is_struck: false,
            letter_space,
            // Those of letters are for all but the spaces.
            word_space: state.space - state.letter_space * size,
        };
        let runs = [Run { text, looks }];
        self.out.text(&Text { runs: &runs, at, matrix, anchor: "start", length: None })
    }
}
