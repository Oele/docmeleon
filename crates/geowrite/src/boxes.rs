//! What stands on pages beside the text: boxes with text, pictures and shapes.

use std::collections::HashSet;

use docmeleon_core::{Budget, Error, Length, Unit};

use crate::blocks::Chunks;
use crate::file::{File, long, word};

/// Objects begin with what class they are of: a word for where the class is from, and its number there.
const OF_LAYER: u16 = 3;
const OF_WRITER: u16 = 6;
/// The layers of the document and of a master page.
const LAYERS: [u16; 2] = [2, 3];
/// Where the text of the document stands on a page.
const REGION: u16 = 0;
/// The boxes of a header and a footer.
const BAND: u16 = 4;
const PICTURE: u16 = 0x0c;
const GROUP: u16 = 0x0d;
const BITMAP: u16 = 0x10;
const TEXTS: std::ops::RangeInclusive<u16> = 0x14..=0x16;

/// Where things stand in an object, from its second part on: the next object, its place on the page, and what is in it.
const NEXT: usize = 0;
const PLACE: usize = 17;
const INSIDE: usize = 25;
/// The first object of a layer.
const FIRST: usize = 45;

/// What an object is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Inside {
    /// The block and the chunk of the object with its text.
    Text(u16, u16),
    Picture,
    Shape,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Object {
    pub(crate) inside: Inside,
    /// Where its upper left corner is, in points. Pages stand below each other.
    pub(crate) left: i64,
    pub(crate) top: i64,
}

/// The block and the chunk that an object points to with a chunk and a word for the block.
pub(crate) fn target(object: &[u8], at: usize, block: u16) -> Option<(u16, u16)> {
    let (chunk, place) = (word(object, at), word(object, at + 2));
    let block = match place >> 12 {
        4 => block,
        7 => File::number(place & 0xfff),
        _ => return None,
    };
    // The last one points back to what it is in, and is odd.
    (chunk != 0 && chunk & 1 == 0).then_some((block, chunk))
}

/// The second part of an object.
fn own(object: &[u8]) -> &[u8] {
    object.get(usize::from(word(object, 4))..).unwrap_or_default()
}

/// All objects of the layer in a block, but for those that only say where the text and its headers and footers stand.
pub(crate) fn objects(file: &File<'_>, block: u16, budget: &mut Budget) -> Result<Vec<Object>, Error> {
    let mut all = Walk { file, budget, seen: HashSet::new(), found: Vec::new() };
    if let Some(chunks) = Chunks::of(file, block) {
        let is_layer =
            |object: &[u8]| word(object, 0) >> 12 == OF_WRITER && LAYERS.contains(&word(object, 2));
        if let Some(layer) = chunks.handles().map(|handle| chunks.get(handle)).find(|object| is_layer(object))
        {
            all.list(target(own(layer), FIRST, block), [0; 2], 1)?;
        }
    }
    Ok(all.found)
}

struct Walk<'a, 'b> {
    file: &'a File<'a>,
    budget: &'b mut Budget,
    seen: HashSet<(u16, u16)>,
    found: Vec<Object>,
}

impl Walk<'_, '_> {
    /// An object and those after it, in a group with this middle.
    fn list(&mut self, first: Option<(u16, u16)>, middle: [i64; 2], depth: usize) -> Result<(), Error> {
        self.budget.depth(depth)?;
        let mut next = first;
        while let Some((block, chunk)) = next.filter(|&at| self.seen.insert(at)) {
            self.budget.memory(64)?;
            let Some(chunks) = Chunks::of(self.file, block) else { break };
            let object = chunks.get(chunk);
            let part = own(object);
            next = target(part, NEXT, block);
            // The middle, and how wide and high it is, all with a fraction before it.
            let place = chunks.get(word(part, PLACE));
            let whole = |at: usize| i64::from(long(place, at).cast_signed());
            let center = [middle[0] + whole(2), middle[1] + whole(8)];
            let size = [14, 18].map(|at| i64::from(word(place, at)));
            let inside = match (word(object, 0) >> 12, word(object, 2)) {
                (OF_LAYER, GROUP) => {
                    self.list(target(part, INSIDE, block), center, depth + 1)?;
                    continue;
                }
                (OF_LAYER, class) if TEXTS.contains(&class) => match target(part, INSIDE, block) {
                    Some((block, chunk)) => Inside::Text(block, chunk),
                    None => continue,
                },
                (OF_LAYER, PICTURE | BITMAP) => Inside::Picture,
                (OF_WRITER, REGION | BAND) => continue,
                _ => Inside::Shape,
            };
            let [left, top] = [0, 1].map(|n| center[n] - size[n] / 2);
            self.found.push(Object { inside, left, top });
        }
        Ok(())
    }
}

/// The box of a header or a footer.
#[derive(Clone, Copy, Debug)]
pub(crate) struct BandBox {
    /// The block and the chunk of the object with its text.
    pub(crate) text: (u16, u16),
    /// Where its text begins from the edges of the paper, and how much room it has there.
    pub(crate) left: Length,
    pub(crate) top: Length,
    pub(crate) width: Length,
    pub(crate) height: Length,
}

/// The box in a chunk, if it is one with a text.
pub(crate) fn band(file: &File<'_>, block: u16, chunk: u16) -> Option<BandBox> {
    /// A box keeps so much free inside its edges.
    const INSIDE_EDGE: Length = Length::points(1);
    let chunks = Chunks::of(file, block)?;
    let part = own(chunks.get(chunk));
    let place = chunks.get(word(part, PLACE));
    // Lengths have 65536ths of a point.
    let fine = |whole: i64, at: usize| {
        Length::new((whole << 16) + i64::from(word(place, at)), Unit::per_inch(72 << 16))
    };
    let middle = [0, 6].map(|at| fine(long(place, at + 2).cast_signed().into(), at));
    let size = [12, 16].map(|at| fine(word(place, at + 2).into(), at));
    let edge = [0, 1].map(|n| middle[n] - size[n].scaled(1, 2) + INSIDE_EDGE);
    let [width, height] = size.map(|size| (size - INSIDE_EDGE.scaled(2, 1)).max(Length::ZERO));
    Some(BandBox { text: target(part, INSIDE, block)?, left: edge[0], top: edge[1], width, height })
}
