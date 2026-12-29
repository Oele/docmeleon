//! The resources of a Macintosh file: pictures, sounds, the looks of a text and more, each with a kind and a number. They stand in the
//! second part of a file, the resource fork; some programs copied that into the first.

use docmeleon_core::{Budget, Error};

/// How long the start is, that of the list and an entry of each of its two parts.
const FORK: usize = 16;
const MAP: usize = 28;
const TYPE: usize = 8;
const ENTRY: usize = 12;

/// Something that a Macintosh keeps under a kind of four letters and a number.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Resource<'a> {
    /// What kind it is.
    pub kind: [u8; 4],
    /// Its number, by which codes name it.
    pub number: u16,
    /// Its bytes.
    pub data: &'a [u8],
}

fn long(data: &[u8], at: usize) -> Option<usize> {
    let bytes = data.get(at..)?.first_chunk()?;
    usize::try_from(u32::from_be_bytes(*bytes)).ok()
}

fn word(data: &[u8], at: usize) -> Option<usize> {
    data.get(at..)?.first_chunk().map(|bytes| u16::from_be_bytes(*bytes).into())
}

/// The resources of a Macintosh file, as Apple's Inside Macintosh describes them: where their data and their list are, the data, and
/// the list, with a part for the kinds and one for the resources of each kind.
pub fn resources<'a>(fork: &'a [u8], budget: &mut Budget) -> Result<Vec<Resource<'a>>, Error> {
    let mut out = Vec::new();
    let place = |at: usize| long(fork, at).filter(|&place| place >= FORK && place <= fork.len());
    let (Some(data), Some(map)) = (place(0), place(4)) else { return Ok(out) };
    let (all, map) = (&fork[data..], &fork[map..]);
    let Some(kinds) = word(map, MAP - 4).and_then(|at| map.get(at..)) else { return Ok(out) };
    // Both counts are one less than what they count.
    let count = word(kinds, 0).map_or(0, |count| (count + 1) & 0xffff);
    for entry in kinds.get(2..).unwrap_or_default().as_chunks::<TYPE>().0.iter().take(count) {
        let [a, b, c, d, ..] = *entry;
        let (Some(count), Some(list)) = (word(entry, 4), word(entry, 6)) else { break };
        for entry in kinds.get(list..).unwrap_or_default().as_chunks::<ENTRY>().0.iter().take(count + 1) {
            budget.work(1)?;
            // The first byte of the place has flags.
            let place = long(entry, 4).unwrap_or(0) & 0xff_ffff;
            let whole = all.get(place..).unwrap_or_default();
            let Some(data) = long(whole, 0).and_then(|len| whole.get(4..)?.get(..len)) else { continue };
            budget.memory(size_of::<Resource<'_>>())?;
            out.push(Resource { kind: [a, b, c, d], number: u16::from_be_bytes([entry[0], entry[1]]), data });
        }
    }
    Ok(out)
}
