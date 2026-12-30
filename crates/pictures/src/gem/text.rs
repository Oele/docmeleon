//! Text in a metafile: each character is a word.

use docmeleon_core::{Error, How};
use docmeleon_packing::charset;

use super::{Ink, Reader, Record, THIN};
use crate::draw::{Looks, Paint, Run, Stroke, Text};
use crate::image::Dot;
use crate::shape::{Matrix, Path, Rect};

/// How letters look and where they come.
#[derive(Clone, Debug)]
pub(super) struct Letters {
    pub(super) ink: Ink,
    font: i16,
    /// What the font is called, for those that no number is known of.
    name: Option<String>,
    size: f64,
    /// By how much its line is turned against the clock, in tenths of degrees.
    turn: f64,
    /// Where the point is: 0 at the left, 1 in the middle, 2 at the right.
    across: i16,
    /// 0 on the baseline, 1 as high as an x, 2 as a capital, 3 below everything, 4 below a g, 5 above everything.
    down: i16,
    effects: i16,
}

/// How much of the size of letters is above the baseline: all of a line, capitals and an x; and how much of a line and of a g is below
/// it.
const ABOVE: f64 = 0.9;
const CAPITAL: f64 = 0.72;
const SMALL: f64 = 0.5;
const BELOW: f64 = 0.22;
const TAIL: f64 = 0.2;

const BOLD: i16 = 1;
const LIGHT: i16 = 2;
const SLANTING: i16 = 4;
const UNDERLINED: i16 = 8;
const HOLLOW: i16 = 0x10;
const SHADOW: i16 = 0x20;

impl Letters {
    pub(super) fn new(ink: Ink) -> Letters {
        Letters { ink, font: 1, name: None, size: 0.0, turn: 0.0, across: 0, down: 0, effects: 0 }
    }

    /// Changes how letters look. None if the record is too short. `inch` is how many units go in an inch.
    pub(super) fn set(&mut self, code: i16, record: &Record<'_>, inch: f64) -> Option<()> {
        match code {
            12 => self.size = record.point(0)?[1].abs() / ABOVE,
            13 => self.turn = record.number(0)?.into(),
            21 => (self.font, self.name) = (record.number(0)?, None),
            39 => [self.across, self.down] = record.numbers(0)?,
            106 => self.effects = record.number(0)?,
            107 => self.size = f64::from(record.number(0)?.max(0)) / 72.0 * inch,
            // A name after one number, for the font that was chosen last.
            230 => {
                let name: String =
                    record.numbers.iter().skip(1).map(|&[byte, _]| charset::atari_st(byte)).collect();
                self.name = Some(name.trim_matches(['\0', ' ']).to_owned()).filter(|name| !name.is_empty());
            }
            // Points, and if there is another word parts of them.
            _ => {
                let part = record.number(1).map_or(0.0, |part| f64::from(part.cast_unsigned()) / 65536.0);
                self.size = (f64::from(record.number(0)?.max(0)) + part) / 72.0 * inch;
            }
        }
        Some(())
    }

    /// From above everything to below everything.
    pub(super) fn set_whole_height(&mut self, height: f64) {
        self.size = height.abs() / (ABOVE + BELOW);
    }

    /// What the font is called, whether it is bold and whether it slants. None for the name if nobody knows.
    fn font(&self) -> (Option<&str>, bool, bool) {
        if let Some(name) = &self.name {
            return (Some(name), false, false);
        }
        match self.font {
            // The one that is in the system, with letters that are all as wide.
            0 | 1 => (Some("Monospace"), false, false),
            // Digital Research's own.
            2..=13 => (Some("Swiss 721"), self.font >= 8, matches!(self.font, 4 | 6 | 7 | 9 | 11 | 13)),
            14..=17 => (Some("Dutch 801"), self.font >= 16, self.font % 2 == 1),
            _ => (None, false, false),
        }
    }
}

impl Reader<'_> {
    pub(super) fn text(&mut self, code: i16, record: &Record<'_>) -> Result<Option<()>, Error> {
        let Some(at) = record.point(0) else { return Ok(None) };
        let at = self.plane.at(at);
        // Text that is as long as is told begins with where there may be more room: between words, and between letters.
        let is_told = (code, record.kind) == (11, 10);
        let Some(words) = record.numbers.get(if is_told { 2 } else { 0 }..) else { return Ok(None) };
        let mut is_known = true;
        let text: String = words
            .iter()
            .map(|&[byte, high]| match (high, byte) {
                // The Atari has another ß than the PC, where this is it.
                (0 | 0xff, 0xe1) => 'ß',
                // Some programs took bytes for numbers with a sign.
                (0 | 0xff, _) => charset::atari_st(byte),
                // What a program put above the letter is its own.
                _ => {
                    is_known = false;
                    charset::atari_st(byte)
                }
            })
            .map(|c| if c.is_control() { ' ' } else { c })
            .collect();
        if !is_known {
            self.out.lose(How::Approximated);
        }
        let count = words.len();
        let length = if is_told {
            record.point(1).map(|[length, _]| length)
        } else {
            // How far each letter is from the last one.
            let apart = (1..=count).map_while(|at| record.point(at)).map(|apart| self.plane.apart(apart));
            (record.points.len() > count).then(|| apart.map(|[x, y]| x.hypot(y)).sum())
        };
        // One letter does not become wider.
        let length = length.filter(|&length| length > 0.0 && count > 1);
        let letters = self.letters.clone();
        let has = |effect: i16| letters.effects & effect != 0;
        let (font, is_bold, is_italic) = letters.font();
        if font.is_none() || has(SHADOW) || self.mode > 2 {
            self.out.lose(How::Approximated);
        }
        // About ten points, if nothing is said.
        let size = if letters.size > 0.0 { letters.size } else { self.inch / 7.2 };
        let baseline = at[1]
            + size
                * match letters.down {
                    1 => SMALL,
                    2 => CAPITAL,
                    3 => -BELOW,
                    4 => -TAIL,
                    5 => ABOVE,
                    _ => 0.0,
                };
        let anchor = match letters.across {
            1 => "middle",
            2 => "end",
            _ => "start",
        };
        let matrix = if letters.turn == 0.0 {
            Matrix::SAME
        } else {
            Matrix::moving(-at[0], -at[1])
                .then(Matrix::turning(-letters.turn / 10.0))
                .then(Matrix::moving(at[0], at[1]))
        };
        if self.mode <= 1 && letters.turn == 0.0 && count > 0 {
            // What is behind the letters becomes white too.
            let about = length.unwrap_or(count as f64 * size / 2.0);
            let left = match anchor {
                "middle" => at[0] - about / 2.0,
                "end" => at[0] - about,
                _ => at[0],
            };
            let around = Rect::of([left, baseline - ABOVE * size], [left + about, baseline + BELOW * size]);
            if !self.out.is_blank(around) {
                if length.is_none() {
                    self.out.lose(How::Approximated);
                }
                let paper = Paint::Color(self.color(Ink::Pen(0)));
                self.out.shape(&Path::rect(around), false, paper, None)?;
            }
        }
        let color = self.color(letters.ink);
        let is_hollow = has(HOLLOW);
        let line = Stroke {
            paint: Paint::Color(color),
            width: (size / 24.0).max(self.inch * THIN),
            dashes: Vec::new(),
            cap: "butt",
            join: "round",
        };
        let pale: Dot = [color[0], color[1], color[2], 128];
        let looks = Looks {
            fill: Paint::Color(match (is_hollow, has(LIGHT)) {
                (true, _) => self.color(Ink::Pen(0)),
                (_, true) => pale,
                _ => color,
            }),
            outline: is_hollow.then_some(line),
            is_bold: is_bold || has(BOLD),
            is_italic: is_italic || has(SLANTING),
            is_underlined: has(UNDERLINED),
            ..Looks::plain(font.unwrap_or("Swiss 721"), size)
        };
        let runs = [Run { text, looks }];
        self.out.text(&Text { runs: &runs, at: [at[0], baseline], matrix, anchor, length })?;
        Ok(Some(()))
    }
}
