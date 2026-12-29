//! Text in a metafile.

use docmeleon_core::{Error, How};
use docmeleon_packing::{charset, windows_font};

use super::{Reader, numbers};
use crate::bytes::Bytes;
use crate::draw::{Looks, Paint, Run, Text};
use crate::letters;
use crate::shape::{Matrix, Path, Rect};

/// A font as a program asked for it.
#[derive(Clone, Debug, Default)]
pub(super) struct Font {
    /// How high its lines are, or if it is less than nothing its letters. Nothing if the program did not care.
    height: f64,
    /// By how much its line is turned against the clock, in tenths of degrees.
    turn: f64,
    is_bold: bool,
    is_italic: bool,
    is_underlined: bool,
    is_struck: bool,
    set: u8,
    name: String,
}

impl Font {
    pub(super) fn read(record: &[u8]) -> Option<Font> {
        let mut bytes = Bytes::new(record);
        let [height, _, turn, _, weight] = numbers(&mut bytes)?;
        let more = bytes.take(8)?;
        let name = bytes.rest();
        let end = name.iter().position(|&byte| byte == 0).unwrap_or(name.len()).min(32);
        let (name, set) = windows_font::name(&name[..end]);
        Some(Font {
            height,
            turn,
            is_bold: weight >= 600.0,
            is_italic: more[0] != 0,
            is_underlined: more[1] != 0,
            is_struck: more[2] != 0,
            // Before Windows 3.1 the name told of the character set.
            set: if more[3] <= 1 { set.map_or(more[3], number_of) } else { more[3] },
            name,
        })
    }
}

/// The character sets that fonts have numbers for, with the pages of codes that they are.
const SETS: [(u8, u16); 17] = [
    (0, 1252),
    (128, 932),
    (129, 949),
    (130, 1361),
    (134, 936),
    (136, 950),
    (161, 1253),
    (162, 1254),
    (163, 1258),
    (177, 1255),
    (178, 1256),
    (186, 1257),
    (204, 1251),
    (222, 874),
    (238, 1250),
    (255, 437),
    (1, 1252),
];

fn number_of(page: u16) -> u8 {
    SETS.iter().find(|set| set.1 == page).map_or(0, |set| set.0)
}

/// How much of the height of a line its letters are, how much of that stands above the baseline, and how much hangs below it, in
/// the fonts that Windows had.
const LETTERS: f64 = 0.88;
const ABOVE: f64 = 0.9;
const BELOW: f64 = 0.22;

impl Reader<'_> {
    pub(super) fn text(&mut self, code: u16, record: &[u8]) -> Result<Option<()>, Error> {
        let mut bytes = Bytes::new(record);
        let mut take = || {
            if code == 0x0521 {
                let len = usize::from(bytes.little()?);
                let text = bytes.take(len)?;
                bytes.take(len % 2)?;
                let [y, x] = numbers(&mut bytes)?;
                return Some(([x, y], text, 0, None, Vec::new()));
            }
            let [y, x] = numbers(&mut bytes)?;
            let (len, options) = (usize::from(bytes.little()?), bytes.little()?);
            let rect = if options & 6 != 0 { Some(numbers::<4>(&mut bytes)?) } else { None };
            // What breaks off is text of which the rest is not there.
            let text = bytes.take(len.min(bytes.rest().len()))?;
            bytes.at += len % 2;
            let widths: Vec<f64> = std::iter::from_fn(|| bytes.little_signed().map(f64::from)).collect();
            Some(([x, y], text, options, rect, widths))
        };
        let Some((at, text, options, rect, widths)) = take() else { return Ok(None) };
        let matrix = self.matrix();
        let rect = rect.map(|rect| self.rect(rect));
        if let Some(rect) = rect.filter(|_| options & 2 != 0) {
            self.out.shape(&Path::rect(rect), false, Paint::Color(self.state.back), None)?;
        }
        let font = self.state.font.clone();
        let [across, down] = [matrix.0[0].abs(), matrix.0[3].abs()];
        let size = match font.height {
            // About twelve points.
            0.0 => 24.0 * self.thin(),
            height if height < 0.0 => -height * down,
            height => height * LETTERS * down,
        };
        let text = self.letters(&font, text, options & 0x10 != 0);
        let count = text.chars().count();
        let is_known = widths.len() >= count && count > 0;
        let length = is_known.then(|| widths.iter().sum::<f64>() * across);
        let align = self.state.align;
        let start = matrix.at(if align & 1 != 0 { self.state.at } else { at });
        let about = length.unwrap_or(count as f64 * size / 2.0);
        if align & 1 != 0 && align & 6 != 6 {
            if length.is_none() {
                self.out.lose(How::Approximated);
            }
            let on = if align & 6 == 2 { -about } else { about };
            self.state.at[0] += on / matrix.0[0];
        }
        let baseline = start[1]
            + match align & 0x18 {
                0x18 => 0.0,
                8 => -BELOW * size,
                _ => ABOVE * size,
            };
        let anchor = match align & 6 {
            6 => "middle",
            2 => "end",
            _ => "start",
        };
        let turn = Matrix::moving(-start[0], -start[1])
            .then(Matrix::turning(-font.turn / 10.0))
            .then(Matrix::moving(start[0], start[1]));
        let is_turned = font.turn != 0.0;
        if self.state.is_opaque && options & 2 == 0 && !is_turned && count > 0 {
            let left = match anchor {
                "middle" => start[0] - about / 2.0,
                "end" => start[0] - about,
                _ => start[0],
            };
            let around = Rect::of([left, baseline - ABOVE * size], [left + about, baseline + BELOW * size]);
            if !self.out.is_blank(around) || self.state.back != crate::image::WHITE {
                if length.is_none() {
                    self.out.lose(How::Approximated);
                }
                self.out.shape(&Path::rect(around), false, Paint::Color(self.state.back), None)?;
            }
        }
        // Stretched, if the picture is; but where the length is known, that is so already.
        let stretch = across / down;
        let matrix = if is_known || (stretch - 1.0).abs() < 0.02 || !stretch.is_finite() {
            if is_turned { turn } else { Matrix::SAME }
        } else {
            let stretched = Matrix([stretch, 0.0, 0.0, 1.0, start[0] * (1.0 - stretch), 0.0]);
            if is_turned { stretched.then(turn) } else { stretched }
        };
        let clip = rect.filter(|_| options & 4 != 0).map(|rect| {
            let clip = self.out.clip().clone();
            let mut inside = clip.clone();
            inside.and_rect(rect);
            self.out.set_clip(inside);
            clip
        });
        let looks = Looks {
            font: if font.name.is_empty() { "Arial".into() } else { font.name.clone() },
            size,
            fill: Paint::Color(self.state.fore),
            outline: None,
            is_bold: font.is_bold,
            is_italic: font.is_italic,
            is_underlined: font.is_underlined,
            is_struck: font.is_struck,
            letter_space: if is_known { 0.0 } else { self.state.letter_space * across },
            word_space: if is_known { 0.0 } else { self.state.word_space * across },
        };
        let runs = [Run { text, looks }];
        self.out.text(&Text { runs: &runs, at: [start[0], baseline], matrix, anchor, length })?;
        if let Some(clip) = clip {
            self.out.set_clip(clip);
        }
        Ok(Some(()))
    }

    /// The characters of a text in a font.
    fn letters(&mut self, font: &Font, text: &[u8], is_by_shape: bool) -> String {
        if is_by_shape {
            // Numbers of the shapes in a font that is not here.
            self.out.lose(How::Dropped);
            return String::new();
        }
        if font.set <= 2 && windows_font::has_signs(&font.name) {
            return letters::text(&font.name, text, self.out);
        }
        if font.set == 2 {
            // Signs of a font that is not known: with that font its own codes show them.
            self.out.lose(How::Approximated);
        }
        if font.set == 77 {
            return charset::mac_roman_text(text);
        }
        let page = SETS.iter().find(|set| set.0 == font.set).map_or(1252, |set| set.1);
        let page = if charset::is_known(page) { page } else { 1252 };
        charset::decode(page, text).chars().map(|c| if c.is_control() { ' ' } else { c }).collect()
    }
}
