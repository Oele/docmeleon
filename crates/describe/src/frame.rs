//! The frames of a document: each has a text, the stacks of styles of its letters, and where it is on the pages.

use docmeleon_core::{Budget, Error, Length};

use crate::file::{File, Part, long, signed};
use crate::style::length;
use crate::table::{Table, tables};

/// The kinds of parts that a frame has.
const BOXES: u16 = 5;
const RUNS: u16 = 6;
const STACKS: u16 = 7;
const TEXT: u16 = 9;
const PICTURE: u16 = 11;
/// How long the record of a box is.
const BOX: usize = 96;
/// More styles than this do not lie on each other.
const HIGHEST: usize = 32;
/// Bits of a code, which stands behind a nought: another byte belongs to it, and it is a tab or an end; from here on, letters are those
/// of Windows. The others do not change what one sees.
const END: u8 = 0x80;
const TAB: u8 = 0x40;
const WINDOWS: u8 = 0x08;

/// What an end has that is the end of a text.
pub(crate) const TEXT_ENDS: u8 = 0x0f;

/// What a text is made of.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Sign {
    /// A letter of OS/2, or else of Windows.
    Letter(u8),
    Windows(u8),
    Tab,
    /// The end of a line, a paragraph, a page or a text.
    End(u8),
}

/// One of them: where it is in the file, and the run it is in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Unit {
    pub sign: Sign,
    pub place: u32,
    pub run: u32,
}

/// Where a frame is on a page: its edges, from the left and the top of the page.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Place {
    pub left: Length,
    pub top: Length,
    pub right: Length,
    pub bottom: Length,
}

/// A frame.
#[derive(Clone, Debug, Default)]
pub(crate) struct Frame {
    pub number: u32,
    pub place: usize,
    pub text: Vec<Unit>,
    /// For each run the styles that lie on each other, by number.
    pub stacks: Vec<Vec<u32>>,
    /// Where it is, on each page that it is on.
    pub boxes: Vec<Place>,
    pub tables: Vec<Table>,
    pub has_picture: bool,
    pub is_damaged: bool,
}

impl Frame {
    /// Reads a frame, which is a part of the file with parts of its own.
    pub(crate) fn parse(file: &File<'_>, part: &Part<'_>, budget: &mut Budget) -> Result<Frame, Error> {
        let parts: Vec<Part<'_>> = file.parts_of(part).collect();
        let find = |kind: u16| parts.iter().find(|part| part.kind == kind).copied().unwrap_or_default();
        let (runs, stacks, letters) = (find(RUNS), find(STACKS), find(TEXT));
        budget.work(letters.data.len() + runs.data.len() + stacks.data.len())?;
        budget.memory(letters.data.len().saturating_mul(size_of::<Unit>()) + stacks.data.len())?;
        budget.memory((runs.data.len() / 8).saturating_mul(size_of::<Vec<u32>>()))?;
        let mut frame = Frame {
            number: long(part.data, 0),
            place: part.place,
            text: units(&letters),
            boxes: find(BOXES).data.as_chunks::<BOX>().0.iter().map(|record| place(record)).collect(),
            tables: tables(&parts),
            has_picture: parts.iter().any(|part| part.kind == PICTURE),
            is_damaged: !part.is_whole || parts.iter().any(|part| !part.is_whole),
            ..Frame::default()
        };
        // A run says how many styles it has and how many letters.
        let mut stacks = stacks.data.as_chunks::<4>().0.iter().map(|number| long(number, 0));
        let mut at = 0usize;
        for run in runs.data.as_chunks::<8>().0 {
            let (count, len) = (long(run, 0) as usize, long(run, 4) as usize);
            let mut stack: Vec<u32> = stacks.by_ref().take(count).collect();
            frame.is_damaged |= stack.len() < count || count > HIGHEST;
            stack.truncate(HIGHEST);
            let to = at.saturating_add(len).min(frame.text.len());
            for unit in &mut frame.text[at..to] {
                unit.run = frame.stacks.len() as u32;
            }
            at = to;
            frame.stacks.push(stack);
        }
        frame.is_damaged |= at < frame.text.len();
        Ok(frame)
    }
}

impl Frame {
    /// How long its text is. A frame that is on all pages has it for each of them, and this is the length of the first one.
    pub(crate) fn first_text(&self) -> usize {
        let end = self.text.iter().position(|unit| unit.sign == Sign::End(TEXT_ENDS));
        end.map_or(self.text.len(), |end| end + 1)
    }
}

fn place(record: &[u8]) -> Place {
    let at = |place: usize| length(signed(record, place)).unwrap_or(Length::ZERO);
    // Heights count down from the top of the page, below nought.
    Place { left: at(4), top: -at(16), right: at(12), bottom: -at(8) }
}

/// Takes a text apart.
fn units(part: &Part<'_>) -> Vec<Unit> {
    let mut units = Vec::with_capacity(part.data.len());
    let (mut at, mut is_windows) = (0, false);
    while let Some(&byte) = part.data.get(at) {
        let place = (part.place + at) as u32;
        let code = part.data.get(at + 1).copied().filter(|_| byte == 0);
        at += 1;
        let sign = match code {
            None if is_windows => Sign::Windows(byte),
            None => Sign::Letter(byte),
            Some(code) => {
                is_windows = code & WINDOWS != 0;
                at += 1;
                if code & (END | TAB) == 0 {
                    continue;
                }
                let more = part.data.get(at).copied().unwrap_or_default();
                at += 1;
                if code & END != 0 { Sign::End(more) } else { Sign::Tab }
            }
        };
        units.push(Unit { sign, place, run: u32::MAX });
    }
    units
}
