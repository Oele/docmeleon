//! What is drawn on the pages: pictures, boxes with text, lines and the like, in a list that versions 2 to 4 have alike.

use std::sync::Arc;

use docmeleon_core::{Budget, Error, Rgb};

use crate::bytes::Bytes;
use crate::file::{Font, Look, Paragraph, Ruler, Thing};

/// Where the number of things stands before a list, and with it where the list starts: in version 2, and in versions 3 and 4.
pub(crate) const COUNT: [usize; 2] = [0x14e, 0x162];

/// Something that is drawn. Lengths are in points.
#[derive(Clone, Debug)]
pub(crate) struct Drawn {
    /// The page that it is on, in version 4 only. There its place is from the top of the text of that page, else from the top of the
    /// text of the first page, and pages count as high as their lines are.
    pub(crate) page: u16,
    pub(crate) top: i32,
    pub(crate) left: i32,
    pub(crate) size: [i32; 2],
    pub(crate) what: What,
}

#[derive(Clone, Debug)]
pub(crate) enum What {
    Thing(Thing),
    /// A box whose text is with those of the others, and ends there.
    Frame(usize),
}

/// A length with sixteen bits behind the point.
fn fixed(bytes: &mut Bytes<'_>) -> Option<i32> {
    Some((bytes.signed_long()?.saturating_add(0x8000)) >> 16)
}

/// Reads so many things of a list, and those in groups after them. Whether it could be read to its end.
pub(crate) fn list(
    bytes: &mut Bytes<'_>,
    count: u16,
    is_old: bool,
    depth: usize,
    out: &mut Vec<Drawn>,
    budget: &mut Budget,
) -> Result<bool, Error> {
    budget.depth(depth)?;
    for _ in 0..count {
        budget.work(1)?;
        budget.memory(size_of::<Drawn>())?;
        if one(bytes, is_old, depth, out, budget)?.is_none() {
            return Ok(false);
        }
    }
    Ok(true)
}

fn one(
    bytes: &mut Bytes<'_>,
    is_old: bool,
    depth: usize,
    out: &mut Vec<Drawn>,
    budget: &mut Budget,
) -> Result<Option<()>, Error> {
    let Some((kind, mut drawn)) = head(bytes, is_old) else { return Ok(None) };
    match kind {
        8 => {
            // Where the group is, and two or three numbers.
            let Some(count) = bytes.take(if is_old { 24 } else { 28 }).and_then(|_| bytes.word()) else {
                return Ok(None);
            };
            return Ok(list(bytes, count, is_old, depth + 1, out, budget)?.then_some(()));
        }
        7 => {
            let place = if is_old { Some(&[][..]) } else { bytes.take(20) };
            let Some(data) = place.and_then(|_| bytes.block()) else { return Ok(None) };
            budget.memory(data.len())?;
            drawn.what = What::Thing(Thing::Picture(Arc::from(data)));
        }
        9 => {
            let Some(paragraphs) = text(bytes, is_old, budget)? else { return Ok(None) };
            drawn.what = What::Thing(Thing::Text(paragraphs));
        }
        15 => {
            // Where its text ends, and what it looks like in a form that is not known.
            let end = bytes.take(48).and_then(|_| bytes.long());
            let rest = bytes.take(2).and_then(|_| bytes.block());
            let (Some(end), Some(_)) = (end, rest) else { return Ok(None) };
            drawn.what = What::Frame(end as usize);
        }
        _ => {
            let is_whole = match kind {
                0..=3 => true,
                // Where an arc starts and how far it goes, and the ellipse that it is of.
                4 => bytes.take(12).is_some(),
                5 => corners(bytes).is_some(),
                _ => false,
            };
            if !is_whole {
                return Ok(None);
            }
        }
    }
    out.push(drawn);
    Ok(Some(()))
}

fn corners(bytes: &mut Bytes<'_>) -> Option<()> {
    bytes.word()?;
    let count = usize::from(bytes.word()?);
    bytes.take(4 + 8 * count).map(|_| ())
}

/// What all things have: their number, their looks, their place and size.
fn head(bytes: &mut Bytes<'_>, is_old: bool) -> Option<(u16, Drawn)> {
    let kind = bytes.word()?;
    let page = bytes.word()?;
    bytes.take(if is_old { 8 } else { 22 })?;
    let [down, across] = [bytes.signed_long()?, bytes.signed_long()?];
    let [left, top, right, bottom] = [fixed(bytes)?, fixed(bytes)?, fixed(bytes)?, fixed(bytes)?];
    // A corner's size or a line's arrow, a number of its own, and flags.
    bytes.take(if is_old { 3 } else { 7 })?;
    let drawn = Drawn {
        page: if is_old { 0 } else { page },
        top: down.saturating_add(top.min(bottom)),
        left: across.saturating_add(left.min(right)),
        size: [right.saturating_sub(left).saturating_abs(), bottom.saturating_sub(top).saturating_abs()],
        what: What::Thing(Thing::Shape(kind)),
    };
    Some((kind, drawn))
}

/// The text of a box, as the Macintosh's TextEdit has it in memory.
fn text(bytes: &mut Bytes<'_>, is_old: bool, budget: &mut Budget) -> Result<Option<Vec<Paragraph>>, Error> {
    let Some(alignment) = bytes.word() else { return Ok(None) };
    if bytes.take(if is_old { 4 } else { 20 }).is_none() {
        return Ok(None);
    }
    let mut blocks = [&[][..]; 6];
    for block in &mut blocks {
        let Some(data) = bytes.block() else { return Ok(None) };
        *block = data;
    }
    let [runs, styles, _, _, _, text] = blocks;
    budget.work(runs.len() + styles.len() + text.len())?;
    let styles: Vec<Look> = styles.as_chunks::<18>().0.iter().map(style).collect();
    budget.memory(size_of_val(&styles[..]))?;
    // From where on a style holds, and its number. One more of them ends the list.
    let count = Bytes::new(runs).word().map_or(0, usize::from);
    let runs = runs.get(20..).unwrap_or(&[]).as_chunks::<4>().0;
    let mut runs = runs.iter().take(count).map(|&[a, b, c, d]| {
        let look = styles.get(usize::from(u16::from_be_bytes([c, d]))).cloned().unwrap_or_default();
        (usize::from(u16::from_be_bytes([a, b])), look)
    });
    use docmeleon_text::Alignment::*;
    let alignment = match alignment {
        1 => Center,
        0xffff => Right,
        _ => Left,
    };
    let ruler = Arc::new(Ruler { alignment, spacing: 2, ..Ruler::default() });
    let empty = Paragraph { ruler, ..Paragraph::default() };
    let mut out = Vec::new();
    let mut paragraph = empty.clone();
    let (_, mut look) = runs.next().unwrap_or_default();
    let mut next = runs.next();
    let mut from = 0;
    for at in 0..=text.len() {
        let is_new = next.as_ref().is_some_and(|(start, _)| *start <= at);
        let byte = text.get(at);
        if is_new || matches!(byte, None | Some(b'\r')) {
            paragraph.text(&look, &text[from.min(at)..at], budget)?;
            from = at;
        }
        while let Some((_, then)) = next.take_if(|(start, _)| *start <= at) {
            look = then;
            next = runs.next();
        }
        if matches!(byte, None | Some(b'\r')) {
            budget.memory(size_of::<Paragraph>())?;
            paragraph.end = look.clone();
            out.push(std::mem::replace(&mut paragraph, empty.clone()));
            from = at + 1;
        }
    }
    Ok(Some(out))
}

/// A style of TextEdit: how often it is used, its height and ascent, its font, its face, its size and its colour.
fn style(data: &[u8; 18]) -> Look {
    let word = |at: usize| u16::from_be_bytes([data[at], data[at + 1]]);
    let face = u16::from(data[8]);
    Look {
        font: Font { number: word(6), name: None },
        size: word(10),
        // Bits 5 and 6 are what characters have as bits 7 and 8.
        style: face & 0x1f | (face & 0x60) << 2,
        color: Rgb { red: word(12), green: word(14), blue: word(16) },
    }
}

impl Drawn {
    /// Where the text of a box ends that is with those of the others.
    pub(crate) fn frame(&self) -> Option<usize> {
        if let What::Frame(end) = self.what { Some(end) } else { None }
    }
}
