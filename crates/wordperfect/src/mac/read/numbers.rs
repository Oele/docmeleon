//! The numbers of paragraphs.

use docmeleon_core::Error;
use docmeleon_text::*;

use super::*;
use crate::build::numbers::{LEVELS, Outline};

/// What the numbers of a text look like that says nothing of it.
const USUAL: [u8; LEVELS] = [0x10, 0x12, 0x14, 0x13, 0x34, 0x33, 0x21, 0x23];

/// An outline: what the numbers of its levels look like, and the last number that each level had.
#[derive(Clone, Debug)]
pub(super) struct Counts {
    shapes: [u8; LEVELS],
    last: [u32; LEVELS],
}

impl Default for Counts {
    fn default() -> Counts {
        Counts { shapes: USUAL, last: [0; LEVELS] }
    }
}

/// What a number of this shape looks like, and what stands before and after it.
fn shape(shape: u8) -> (NumberKind, &'static str, &'static str) {
    let kind = match shape & 15 {
        0 => NumberKind::UpperRoman,
        1 => NumberKind::LowerRoman,
        2 => NumberKind::UpperLetter,
        3 => NumberKind::LowerLetter,
        _ => NumberKind::Decimal,
    };
    let (before, after) = match shape >> 4 {
        1 => ("", "."),
        2 => ("", ")"),
        3 => ("(", ")"),
        _ => ("", ""),
    };
    (kind, before, after)
}

impl Counts {
    /// What a code defines: after what held before it come the shapes, and the numbers before the first ones.
    pub(super) fn new(data: &[u8]) -> Option<Counts> {
        let (shapes, last) = data.get(24..48)?.split_first_chunk()?;
        Some(Counts { shapes: *shapes, last: std::array::from_fn(|i| word(last, 2 * i).unwrap_or(0).into()) })
    }

    fn outline(shapes: [u8; LEVELS]) -> Outline {
        let label = |(i, of): (usize, u8)| {
            let (_, before, after) = shape(of);
            let text = |text: &str| (!text.is_empty()).then(|| LabelPart::Text(text.to_owned()));
            [text(before), Some(LabelPart::Number(i as u8)), text(after)].into_iter().flatten().collect()
        };
        Outline {
            kinds: shapes.map(|of| Some(shape(of).0)),
            labels: shapes.into_iter().enumerate().map(label).collect(),
        }
    }
}

impl Reader<'_> {
    /// The number of a paragraph. The file has it only as WordPerfect last counted it, if it did.
    pub(super) fn number(&mut self, data: &[u8], story: &mut Story) -> Result<(), Error> {
        let (level, of) = match *data {
            // A sign that another program had there.
            [_, 0, ..] | [] | [_] => {
                self.out.lose(What::List, How::Dropped);
                return Ok(());
            }
            [level, of, ..] => (usize::from(level & 7), of),
        };
        let number = self.counts.last[level].saturating_add(1);
        self.counts.last[level] = number;
        self.counts.last[level + 1..].fill(0);

        let (kind, before, after) = shape(of);
        let number = kind.show(number, None);
        let mut shapes = self.counts.shapes;
        shapes[level] = of;
        let outline = self.out.numbers.outline(&shapes, &mut self.out.budget, || Counts::outline(shapes))?;
        let from = self.out.cut(story);
        let place = before.len()..before.len() + number.len();
        self.letters(&format!("{before}{number}{after}"), story)?;
        let end = story.open.inlines.len();
        self.out.number(story, (from, end), (outline, level as u8), &[(level as u8, place)])
    }
}
