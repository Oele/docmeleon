//! The container that a file is: Bento, as Apple published it.
//!
//! Its end says where the table of contents is. That gives for each object and each property the places in the file of its value,
//! as numbers of 32 bits with the lowest byte first. One object has the streams of Word Pro as its properties; each property is an
//! object too, which has the stream's name.

use std::borrow::Cow;
use std::collections::HashMap;
use std::ops::Range;

use docmeleon_core::{Budget, Error};

/// What stands in the last bytes of a file.
const LABEL: usize = 24;
const MAGIC: &[u8] = b"\xa4CM\xa5Hdr\xd7";
/// The object with the streams.
const STREAMS: u32 = 0x1_0000;
/// The property with the name of an object.
const NAME: u32 = 0x18;
/// Entries of the table do not go over the end of a block of this length.
const BLOCK: usize = 1024;

/// The streams of a file.
pub(crate) struct Container<'a> {
    data: &'a [u8],
    streams: Vec<Stream<'a>>,
}

struct Stream<'a> {
    name: &'a [u8],
    pieces: Vec<Range<usize>>,
}

/// What the table of contents gives.
#[derive(Default)]
struct Contents<'a> {
    /// The names of properties.
    names: HashMap<u32, &'a [u8]>,
    /// The streams by their properties, in the order of the file.
    streams: Vec<(u32, Vec<Range<usize>>)>,
}

fn u32_at(data: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(*data.get(at..)?.first_chunk()?))
}

/// The table of contents, and where it stands.
fn table(data: &[u8]) -> Option<&[u8]> {
    let label = data.last_chunk::<LABEL>()?;
    let label = label.strip_prefix(MAGIC)?;
    let (at, len) = (u32_at(label, 8)? as usize, u32_at(label, 12)? as usize);
    data.get(at..at.checked_add(len)?)
}

impl<'a> Container<'a> {
    /// Finds the streams. There are none if the end of the file is missing.
    pub(crate) fn open(data: &'a [u8], budget: &mut Budget) -> Result<Container<'a>, Error> {
        let mut contents = Contents::default();
        if let Some(table) = table(data) {
            budget.work(table.len())?;
            contents.read(data, table, budget)?;
        }
        let Contents { names, streams } = contents;
        let streams = streams.into_iter().map(|(property, pieces)| {
            let name = names.get(&property).copied().unwrap_or_default();
            Stream { name: name.split(|&byte| byte == 0).next().unwrap_or_default(), pieces }
        });
        Ok(Container { data, streams: streams.collect() })
    }

    /// The stream with this name.
    pub(crate) fn stream(&self, name: &[u8], budget: &mut Budget) -> Result<Option<Cow<'a, [u8]>>, Error> {
        let Some(stream) = self.streams.iter().find(|stream| stream.name == name) else { return Ok(None) };
        let pieces = stream.pieces.iter().filter_map(|piece| self.data.get(piece.clone()));
        if let [_] = &stream.pieces[..] {
            return Ok(pieces.map(Cow::Borrowed).next());
        }
        budget.memory(pieces.clone().map(<[u8]>::len).fold(0, usize::saturating_add))?;
        Ok(Some(Cow::Owned(pieces.flatten().copied().collect())))
    }
}

impl<'a> Contents<'a> {
    fn read(&mut self, data: &'a [u8], table: &'a [u8], budget: &mut Budget) -> Result<(), Error> {
        let (mut object, mut property) = (0, 0);
        let mut at = 0;
        while let Some(&code) = table.get(at) {
            at += 1;
            let number = |n: usize| u32_at(table, at + 4 * n);
            // How many numbers come after the code.
            let numbers = match code {
                1 => 3,
                2 | 5 | 6 => 2,
                3 | 4 | 10..=16 => 1,
                24 => {
                    at = at.next_multiple_of(BLOCK);
                    continue;
                }
                _ => 0,
            };
            if numbers > 0 && number(numbers - 1).is_none() {
                break;
            }
            let [first, second] = [0, 1].map(|n| number(n).unwrap_or(0));
            match code {
                1 => (object, property) = (first, second),
                2 => property = first,
                // A place in the file, or one more.
                5 | 6 => {
                    let from = (first as usize).min(data.len());
                    let piece = from..from.saturating_add(second as usize).min(data.len());
                    if object == STREAMS {
                        self.piece(property, piece, budget)?;
                    } else if property == NAME {
                        budget.memory(64)?;
                        self.names.entry(object).or_insert(&data[piece]);
                    }
                }
                _ => {}
            }
            at += 4 * numbers;
        }
        Ok(())
    }

    fn piece(&mut self, property: u32, piece: Range<usize>, budget: &mut Budget) -> Result<(), Error> {
        budget.memory(size_of::<Range<usize>>() * 2)?;
        match self.streams.last_mut() {
            Some((last, pieces)) if *last == property => pieces.push(piece),
            _ => {
                budget.memory(size_of::<Stream<'_>>() * 2)?;
                self.streams.push((property, vec![piece]));
            }
        }
        Ok(())
    }
}
