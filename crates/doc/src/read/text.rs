//! Where the characters of the text are, and what is said of them: the pieces of the text laid over the runs of the file
//! ([MS-DOC] 2.4.1, 2.4.2 and 2.4.6).

use std::ops::Range;

use docmeleon_core::{Budget, Error};

use crate::prl::{Prl, prls, short_code};
use crate::records::{Piece, Records};

/// Characters that come after each other in the file and look the same.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Stretch {
    /// Which characters of the document.
    pub(super) chars: Range<u32>,
    /// Where they are in the main stream.
    at: usize,
    is_wide: bool,
    /// Where it is said what they look like, in the main stream.
    said: Range<usize>,
    /// What is said of the whole piece.
    of_piece: u16,
}

/// The mark at the end of a paragraph, of a cell or of a row.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Mark {
    /// Which character it is.
    at: u32,
    unit: u16,
    /// Where it is in the main stream.
    byte: usize,
    of_piece: u16,
}

/// A paragraph: its characters without the mark at its end.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct ParaAt {
    pub(super) chars: Range<u32>,
    /// The mark: 13 for a paragraph, 7 for a cell or a row, 12 for a section; 0 if there is none.
    pub(super) mark: u16,
    /// What is said of it: its place in [`Records::paras`].
    run: Option<usize>,
    of_piece: u16,
}

/// The text of a file.
#[derive(Debug, Default)]
pub(super) struct Text {
    stretches: Vec<Stretch>,
    marks: Vec<Mark>,
    /// Where fields start and end.
    fields: Vec<(u32, u16)>,
}

pub(super) const PARAGRAPH: u16 = 13;
pub(super) const CELL: u16 = 7;
pub(super) const FIELD: u16 = 0x13;
pub(super) const FIELD_END: u16 = 0x15;
const SECTION: u16 = 12;

fn unit(records: &Records, at: usize, is_wide: bool) -> u16 {
    let byte = |at: usize| records.main.get(at).copied().unwrap_or(0);
    if is_wide { u16::from_le_bytes([byte(at), byte(at + 1)]) } else { u16::from(byte(at)) }
}

impl Text {
    pub(super) fn new(records: &Records, budget: &mut Budget) -> Result<Text, Error> {
        let mut text = Text::default();
        for piece in &records.pieces {
            text.lay(records, piece, budget)?;
            text.find_marks(records, piece, budget)?;
        }
        Ok(text)
    }

    fn lay(&mut self, records: &Records, piece: &Piece, budget: &mut Budget) -> Result<(), Error> {
        let (width, bytes) = (piece.width(), piece.bytes());
        let first = records.chars.partition_point(|run| run.bytes.end <= bytes.start);
        let mut have = piece.chars.start;
        let mut put = |to: u32, said: Range<usize>, budget: &mut Budget| -> Result<(), Error> {
            if to > have {
                budget.memory(size_of::<Stretch>())?;
                let at = piece.at + (have - piece.chars.start) as usize * width;
                self.stretches.push(Stretch {
                    chars: have..to,
                    at,
                    is_wide: piece.is_wide,
                    said,
                    of_piece: piece.said,
                });
                have = to;
            }
            Ok(())
        };
        let place = |byte: usize| {
            let chars = (byte.clamp(bytes.start, bytes.end) - bytes.start) / width;
            piece.chars.start + chars as u32
        };
        for run in records.chars[first..].iter().take_while(|run| run.bytes.start < bytes.end) {
            budget.work(1)?;
            put(place(run.bytes.start), 0..0, budget)?;
            put(place(run.bytes.end), run.said.clone(), budget)?;
        }
        put(piece.chars.end, 0..0, budget)
    }

    fn find_marks(&mut self, records: &Records, piece: &Piece, budget: &mut Budget) -> Result<(), Error> {
        let width = piece.width();
        budget.work(piece.bytes().len())?;
        for (k, at) in piece.chars.clone().enumerate() {
            let byte = piece.at + k * width;
            let unit = unit(records, byte, piece.is_wide);
            if matches!(unit, FIELD | FIELD_END) {
                budget.memory(size_of::<(u32, u16)>())?;
                self.fields.push((at, unit));
            }
            let is_mark = match unit {
                PARAGRAPH | CELL => true,
                // Elsewhere it begins a new page.
                SECTION => {
                    records.sections.binary_search_by_key(&(at + 1), |section| section.chars.end).is_ok()
                }
                _ => false,
            };
            if is_mark {
                budget.memory(size_of::<Mark>())?;
                self.marks.push(Mark { at, unit, byte, of_piece: piece.said });
            }
        }
        Ok(())
    }

    /// Where fields start in a part of the text that do not end there.
    pub(super) fn fields_without_end(
        &self,
        chars: &Range<u32>,
        budget: &mut Budget,
    ) -> Result<Vec<u32>, Error> {
        let first = self.fields.partition_point(|(at, _)| *at < chars.start);
        let mut open = Vec::new();
        for (at, unit) in self.fields[first..].iter().take_while(|(at, _)| *at < chars.end) {
            budget.work(1)?;
            if *unit == FIELD {
                budget.memory(size_of::<u32>())?;
                open.push(*at);
            } else {
                open.pop();
            }
        }
        Ok(open)
    }

    /// The paragraphs in a part of the text.
    pub(super) fn paragraphs(
        &self,
        records: &Records,
        chars: Range<u32>,
        budget: &mut Budget,
    ) -> Result<Vec<ParaAt>, Error> {
        let run_at = |byte: usize| {
            let run = records.paras.partition_point(|run| run.bytes.end <= byte);
            records.paras.get(run).filter(|run| run.bytes.contains(&byte)).map(|_| run)
        };
        let first = self.marks.partition_point(|mark| mark.at < chars.start);
        let mut paragraphs = Vec::new();
        let mut start = chars.start;
        for mark in self.marks[first..].iter().take_while(|mark| mark.at < chars.end) {
            budget.memory(size_of::<ParaAt>())?;
            budget.work(8)?;
            paragraphs.push(ParaAt {
                chars: start..mark.at,
                mark: mark.unit,
                run: run_at(mark.byte),
                of_piece: mark.of_piece,
            });
            start = mark.at + 1;
        }
        // Text without a mark behind it, but for characters that are not in the file. Its last character says what a mark would.
        let have = self.stretches.last().map_or(0, |last| last.chars.end).min(chars.end);
        if start < have
            && let Some(last) = self.stretch(self.stretch_at(have - 1))
        {
            let (run, of_piece) = (run_at(last.byte(have - 1)), last.of_piece);
            paragraphs.push(ParaAt { chars: start..have, mark: 0, run, of_piece });
        }
        Ok(paragraphs)
    }

    /// The place in the list of the stretch that has a character, or of the next one.
    pub(super) fn stretch_at(&self, at: u32) -> usize {
        self.stretches.partition_point(|stretch| stretch.chars.end <= at)
    }

    pub(super) fn stretch(&self, place: usize) -> Option<&Stretch> {
        self.stretches.get(place)
    }
}

impl Stretch {
    /// Where in the main stream the character at a place in the text is.
    fn byte(&self, at: u32) -> usize {
        let width = if self.is_wide { 2 } else { 1 };
        self.at + (at - self.chars.start) as usize * width
    }

    /// The character at a place in the text.
    pub(super) fn unit(&self, records: &Records, at: u32) -> u16 {
        let unit = unit(records, self.byte(at), self.is_wide);
        // One byte has the letters of Windows in the West.
        if self.is_wide || !(0x80..0xa0).contains(&unit) { unit } else { west(unit as u8) }
    }

    /// What is said of how it looks.
    pub(super) fn prls<'r>(&self, records: &'r Records) -> impl Iterator<Item = Prl<'r>> + Clone + use<'r> {
        let own = records.main.get(self.said.clone()).unwrap_or_default();
        with_piece(own, records, self.of_piece)
    }

    /// Whether another one has the same said of it.
    pub(super) fn is_like(&self, other: &Stretch) -> bool {
        (&self.said, self.of_piece) == (&other.said, other.of_piece)
    }

    pub(super) fn said_len(&self) -> usize {
        self.said.len()
    }
}

impl ParaAt {
    /// The number of its style. A file that was saved fast may say another one with the piece.
    pub(super) fn style(&self, records: &Records) -> u16 {
        let own = self.run.map_or(0, |run| records.paras[run].style);
        self.of_piece(records).prls().fold(own, |style, prl| match prl.code {
            0x4600 => prl.word(),
            0x2602 if matches!(style, 1..=9) => {
                style.saturating_add_signed((prl.byte() as i8).into()).clamp(1, 9)
            }
            _ => style,
        })
    }

    /// What is said of it.
    pub(super) fn said<'r>(&self, records: &'r Records) -> &'r [u8] {
        self.run.and_then(|run| records.main.get(records.paras[run].said.clone())).unwrap_or_default()
    }

    /// What is said of the piece that its mark is in.
    pub(super) fn of_piece<'r>(&self, records: &'r Records) -> Pieced<'r> {
        pieced(records, self.of_piece)
    }
}

/// What is said of a piece: nothing, one short change, or a row of them.
#[derive(Clone, Debug)]
pub(super) struct Pieced<'r> {
    /// The code and its operand, which has one byte.
    short: Option<(u16, u8)>,
    pub(super) long: &'r [u8],
}

fn pieced<'r>(records: &'r Records, said: u16) -> Pieced<'r> {
    if said & 1 != 0 {
        let range = records.said.get(usize::from(said >> 1)).cloned();
        Pieced { short: None, long: range.and_then(|range| records.table.get(range)).unwrap_or_default() }
    } else {
        let short = short_code(said >> 1 & 0x7f).map(|code| (code, (said >> 8) as u8));
        Pieced { short, long: &[] }
    }
}

/// All bytes, for the operand of a short change.
static BYTES: [u8; 256] = {
    let mut bytes = [0; 256];
    let mut n = 0;
    while n < 256 {
        bytes[n] = n as u8;
        n += 1;
    }
    bytes
};

impl<'r> Pieced<'r> {
    pub(super) fn prls(self) -> impl Iterator<Item = Prl<'r>> + Clone {
        let short = self.short.map(|(code, byte)| {
            let at = usize::from(byte);
            Prl { code, operand: &BYTES[at..=at] }
        });
        short.into_iter().chain(prls(self.long))
    }
}

fn with_piece<'r>(
    own: &'r [u8],
    records: &'r Records,
    said: u16,
) -> impl Iterator<Item = Prl<'r>> + Clone + use<'r> {
    prls(own).chain(pieced(records, said).prls())
}

/// The letter that a byte is in Windows in the West.
pub(super) fn west(byte: u8) -> u16 {
    let bytes = [byte];
    let text = docmeleon_packing::charset::decode(1252, &bytes);
    text.encode_utf16().next().unwrap_or(0xfffd)
}
