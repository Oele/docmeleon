//! What is in blocks: chunks, and arrays in one chunk or over many blocks.

use docmeleon_core::{Budget, Error};

use crate::file::{File, long, word};

/// The bytes before the list of chunks in a block that has some.
const HEAD: usize = 16;

/// A block with chunks. Each has a handle, which is where the list says its place.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Chunks<'a> {
    pub(crate) block: &'a [u8],
}

impl<'a> Chunks<'a> {
    pub(crate) fn of(file: &File<'a>, number: u16) -> Option<Chunks<'a>> {
        file.block(number).filter(|block| block.len() >= HEAD).map(|block| Chunks { block })
    }

    /// The handle of the first one.
    pub(crate) fn first(self) -> u16 {
        word(self.block, 2)
    }

    /// All handles.
    pub(crate) fn handles(self) -> impl Iterator<Item = u16> {
        let count = word(self.block, 10);
        (0..count).map_while(move |n| self.first().checked_add(n.checked_mul(2)?))
    }

    /// The bytes of one, none if it is not there.
    pub(crate) fn get(self, handle: u16) -> &'a [u8] {
        let at = usize::from(word(self.block, usize::from(handle)));
        if usize::from(handle) < HEAD || at < HEAD || at == 0xffff {
            return &[];
        }
        // Its length stands before it, and counts itself.
        let len = usize::from(word(self.block, at - 2)).saturating_sub(2);
        self.block.get(at..).map(|rest| &rest[..len.min(rest.len())]).unwrap_or_default()
    }
}

/// The elements of an array in a chunk.
pub(crate) fn elements<'a>(array: &'a [u8], budget: &mut Budget) -> Result<Vec<&'a [u8]>, Error> {
    let (count, size, start) =
        (usize::from(word(array, 0)), usize::from(word(array, 2)), usize::from(word(array, 6)));
    let rest = array.get(start..).unwrap_or_default();
    if size > 0 {
        budget.memory(count * size_of::<&[u8]>())?;
        return Ok(rest.chunks_exact(size).take(count).collect());
    }
    // They are not as long as each other: a list says where each begins.
    let count = count.min(rest.len() / 2);
    budget.memory(count * size_of::<&[u8]>())?;
    let place = |n: usize| if n < count { usize::from(word(rest, 2 * n)) } else { array.len() };
    Ok((0..count).map(|n| array.get(place(n)..place(n + 1)).unwrap_or_default()).collect())
}

/// An array over many blocks: the arrays that it is made of. The block with this number says where they are.
pub(crate) fn parts<'a>(file: &File<'a>, number: u16, budget: &mut Budget) -> Result<Vec<&'a [u8]>, Error> {
    let mut all = Vec::new();
    let mut directory = Chunks::of(file, number);
    while let Some(chunks) = directory {
        // This ends as well if a damaged file goes round in a circle.
        budget.work(chunks.block.len() + 1000)?;
        let lines = elements(chunks.get(word(chunks.block, 18)), budget)?;
        budget.memory(lines.len() * size_of::<&[u8]>())?;
        // The first line is for what comes before the first element: nothing.
        let blocks = lines.into_iter().map(|line| word(line, 6)).filter(|&part| part != 0);
        all.extend(blocks.filter_map(|part| Chunks::of(file, part)).map(|part| part.get(part.first())));
        directory = match word(chunks.block, 20) {
            0 => None,
            next => Chunks::of(file, next),
        };
    }
    Ok(all)
}

/// The elements of such an array one after the other, if they are all as long.
pub(crate) fn large(
    file: &File<'_>,
    number: u16,
    size: usize,
    budget: &mut Budget,
) -> Result<Option<Vec<u8>>, Error> {
    if Chunks::of(file, number).is_none() {
        return Ok(None);
    }
    let mut all = Vec::new();
    for array in parts(file, number, budget)? {
        let start = usize::from(word(array, 6));
        let len = usize::from(word(array, 0)) * size;
        let bytes = array.get(start..).map(|rest| &rest[..len.min(rest.len())]).unwrap_or_default();
        budget.memory(2 * bytes.len())?;
        all.extend_from_slice(bytes);
    }
    Ok(Some(all))
}

/// The number at the head of a run that says where it begins.
pub(crate) fn three_bytes(element: &[u8]) -> u32 {
    long(element, 0) & 0xff_ffff
}
