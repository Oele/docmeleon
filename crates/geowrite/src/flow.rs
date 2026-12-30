//! A text with the runs over it, as an object of the system keeps them: in chunks of its own block if it is short, and else in
//! arrays over many blocks.

use docmeleon_core::{Budget, Error};

use crate::blocks::{Chunks, elements, large, three_bytes};
use crate::file::{File, word};

/// Where the place of the text stands in the object, from the second part of the object on. The other places follow it.
const TEXT: usize = 17;
/// The bit of an object that has its text in an array over many blocks.
const IS_LARGE: u8 = 0x80;
/// What stands before the place of runs that only some texts have, behind the parts that all have.
const LINKS: [u8; 4] = [0x03, 0x48, 6, 0];
const GRAPHICS: [u8; 4] = [0x07, 0x48, 6, 0];
/// The length of one run in the file.
const RUN: usize = 5;

/// From here on, up to the next run, letters or paragraphs are as an element says.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Run {
    pub(crate) start: usize,
    pub(crate) element: u16,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Flow {
    /// Its letters, without the 0 at its end.
    pub(crate) text: Vec<u8>,
    pub(crate) chars: Vec<Run>,
    pub(crate) paras: Vec<Run>,
    pub(crate) graphics: Vec<Run>,
    /// Where links and their targets are.
    pub(crate) links: Vec<Run>,
}

impl Flow {
    /// The text of the object in a chunk. None if there is no such object.
    pub(crate) fn of(
        file: &File<'_>,
        block: u16,
        chunk: u16,
        budget: &mut Budget,
    ) -> Result<Option<Flow>, Error> {
        let Some(chunks) = Chunks::of(file, block) else { return Ok(None) };
        let object = chunks.get(chunk);
        let Some(own) = object.get(usize::from(word(object, 4)) + TEXT..).filter(|own| own.len() > 10) else {
            return Ok(None);
        };
        let is_large = own[10] & IS_LARGE != 0;
        let text = if is_large {
            large(file, word(own, 0), 1, budget)?
        } else {
            let text = chunks.get(word(own, 0));
            budget.memory(text.len())?;
            Some(text.to_vec())
        };
        let Some(mut text) = text else { return Ok(None) };
        if text.last() == Some(&0) {
            text.pop();
        }
        let mut runs = |place: u16| -> Result<Vec<Run>, Error> {
            let run = |run: &[u8]| Run { start: three_bytes(run) as usize, element: word(run, 3) };
            if place == 0 {
                Ok(Vec::new())
            } else if is_large {
                let all = large(file, place, RUN, budget)?.unwrap_or_default();
                budget.memory(all.len() * 4)?;
                Ok(all.as_chunks::<RUN>().0.iter().map(|own| run(own)).collect())
            } else {
                let all = elements(chunks.get(place), budget)?;
                budget.memory(all.len() * size_of::<Run>())?;
                Ok(all.into_iter().map(run).collect())
            }
        };
        let further = |name: [u8; 4]| {
            let at = own.windows(4).position(|bytes| bytes == name);
            at.map_or(0, |at| word(own, at + 4))
        };
        Ok(Some(Flow {
            chars: runs(word(own, 2))?,
            paras: runs(word(own, 4))?,
            graphics: runs(further(GRAPHICS))?,
            links: runs(further(LINKS))?,
            text,
        }))
    }
}

impl Flow {
    /// Puts another text behind it.
    pub(crate) fn add(&mut self, other: Flow) {
        let start = self.text.len();
        let behind = |run: Run| Run { start: start + run.start, ..run };
        self.text.extend(other.text);
        self.chars.extend(other.chars.into_iter().map(behind));
        self.paras.extend(other.paras.into_iter().map(behind));
        self.graphics.extend(other.graphics.into_iter().map(behind));
        self.links.extend(other.links.into_iter().map(behind));
    }
}

/// The element for a place in the text, and where the next run begins.
pub(crate) fn run_at(runs: &[Run], at: usize) -> (Option<u16>, usize) {
    let next = runs.partition_point(|run| run.start <= at);
    let element = next.checked_sub(1).map(|run| runs[run].element);
    (element, runs.get(next).map_or(usize::MAX, |run| run.start.max(at + 1)))
}
