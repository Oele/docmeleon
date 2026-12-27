//! The parts of a file: a prefix with packets, and the text.
//!
//! The prefix starts with sixteen bytes that every file of WordPerfect Corporation has: which program and what kind of file, and where
//! the text starts. After them come blocks of an index, five entries in each, which say where the packets are: fonts, styles,
//! settings and pictures.

use std::borrow::Cow;

use docmeleon_core::{Budget, Error, Limits, What};

/// How long the start of the prefix is, and an entry of the index.
const HEAD: usize = 16;
const ENTRY: usize = 10;
/// How many entries a block has, with its own one at the start.
const ENTRIES: usize = 5;

/// What an entry is of that is no packet.
const END: u16 = 0;
const BLOCK: u16 = 0xfffb;
const FIRST_NONE: u16 = 0xfffc;
/// The packet with all pictures.
const PICTURES: u16 = 8;

fn word(data: &[u8], at: usize) -> Option<u16> {
    data.get(at..at.checked_add(2)?).map(|b| u16::from_le_bytes([b[0], b[1]]))
}

fn long(data: &[u8], at: usize) -> Option<usize> {
    data.get(at..at.checked_add(4)?).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as usize)
}

/// Which programs a file is of.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Version {
    /// WordPerfect 5.0.
    V50,
    /// WordPerfect 5.1, 5.2 and 6.0 for Unix terminals, and 5.1 and 5.2 for Windows.
    V51,
}

/// A file, of which only the start is looked at; [`File::parts`] goes on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct File<'a> {
    data: Cow<'a, [u8]>,
    version: Version,
}

/// What is in a file.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Parts<'a> {
    /// The packets of the prefix, in their order, but for the pictures and those that were deleted.
    pub packets: Vec<Packet<'a>>,
    /// The files of the pictures.
    pub pictures: Vec<Cow<'a, [u8]>>,
    /// The text, for [`codes`](crate::codes).
    pub text: Cow<'a, [u8]>,
    /// How many things in the prefix are damaged.
    pub damaged: u32,
}

/// Something in the prefix.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Packet<'a> {
    /// What it is: 1 the summary, 3 the codes before the text, 7 the names of fonts, 15 the fonts, 256 to 511 styles, and so on.
    pub kind: u16,
    /// Its data.
    pub data: Cow<'a, [u8]>,
}

/// The version that a file is of, if it is a document of WordPerfect 5.
pub fn version(data: &[u8]) -> Option<Version> {
    head(data).ok()
}

fn head(data: &[u8]) -> Result<Version, Error> {
    let head = data.get(..HEAD).filter(|head| head.starts_with(b"\xffWPC")).ok_or(Error::NotThisFormat)?;
    // A file of the program WordPerfect that is a document.
    if head[8..10] != [1, 10] {
        return Err(Error::NotThisFormat);
    }
    let version = match head[10..12] {
        [0, 0] => Version::V50,
        [0, _] => Version::V51,
        _ => return Err(Error::UnsupportedVersion),
    };
    if head[12..14] == [0, 0] { Ok(version) } else { Err(Error::Protected) }
}

impl<'a> File<'a> {
    /// Takes a file, if it is a document of WordPerfect 5.
    pub fn parse(data: &'a [u8]) -> Result<File<'a>, Error> {
        Ok(File { data: Cow::Borrowed(data), version: head(data)? })
    }

    /// The bytes of the file.
    pub fn to_bytes(&self) -> Vec<u8> {
        self.data.to_vec()
    }

    /// Which programs it is of.
    pub fn version(&self) -> Version {
        self.version
    }

    /// Takes the file apart. What is damaged is as long as the file goes, or left out, and counted.
    pub fn parts(&self, limits: &Limits) -> Result<Parts<'_>, Error> {
        let (data, mut budget) = (&self.data[..], Budget::new(limits));
        let mut parts = Parts::default();
        let start = long(data, 4).unwrap_or(0);
        if (HEAD..=data.len()).contains(&start) {
            parts.text = Cow::Borrowed(&data[start..]);
        } else {
            parts.damaged += 1;
        }
        let mut block = HEAD;
        // The blocks of a whole file come after each other, so none is read twice.
        loop {
            budget.work(ENTRY)?;
            let (Some(BLOCK), Some(entries), Some(next)) =
                (word(data, block), word(data, block + 2), long(data, block + 6))
            else {
                // A prefix without any packet has no block either.
                parts.damaged += u32::from(block < start);
                break;
            };
            for entry in 1..usize::from(entries) {
                budget.work(ENTRY)?;
                let at = block + entry * ENTRY;
                let (Some(kind), Some(len), Some(place)) =
                    (word(data, at), long(data, at + 2), long(data, at + 6))
                else {
                    parts.damaged += 1;
                    break;
                };
                match kind {
                    END => return Ok(parts),
                    PICTURES => pictures(data, place, &mut parts, &mut budget)?,
                    FIRST_NONE.. => {}
                    _ => {
                        let rest = data.get(place..).unwrap_or_default();
                        parts.damaged += u32::from(rest.len() < len);
                        budget.memory(size_of::<Packet<'_>>())?;
                        parts
                            .packets
                            .push(Packet { kind, data: Cow::Borrowed(&rest[..len.min(rest.len())]) });
                    }
                }
            }
            if next == 0 {
                break;
            }
            if next <= block {
                parts.damaged += 1;
                break;
            }
            block = next;
        }
        Ok(parts)
    }

    /// A file with these parts.
    pub fn from_parts(parts: &Parts<'_>, version: Version) -> Result<File<'static>, Error> {
        let mut data = b"\xffWPC\0\0\0\0\x01\x0a\0\0\0\0\0\0".to_vec();
        data[11] = u8::from(version == Version::V51);
        let place =
            |at: usize| u32::try_from(at).map(u32::to_le_bytes).or(Err(Error::DoesNotFit(What::Picture)));
        // The pictures come last, with a length of only their number.
        let mut entries: Vec<_> =
            parts.packets.iter().map(|packet| (packet.kind, Some(&packet.data[..]))).collect();
        entries.push((PICTURES, None));
        let blocks = entries.chunks(ENTRIES - 1);
        let last = blocks.len() - 1;
        for (i, some) in blocks.enumerate() {
            let block = data.len();
            data.resize(block + ENTRIES * ENTRY, 0);
            data[block..block + 2].copy_from_slice(&BLOCK.to_le_bytes());
            data[block + 2] = ENTRIES as u8;
            data[block + 4] = (ENTRIES * ENTRY) as u8;
            for (j, (kind, packet)) in some.iter().enumerate() {
                let (at, start) = (block + (j + 1) * ENTRY, data.len());
                let len = match packet {
                    Some(packet) => {
                        data.extend_from_slice(packet);
                        packet.len()
                    }
                    None => {
                        put_pictures(&parts.pictures, &mut data)?;
                        2
                    }
                };
                data[at..at + 2].copy_from_slice(&kind.to_le_bytes());
                data[at + 2..at + 6].copy_from_slice(&place(len)?);
                data[at + 6..at + 10].copy_from_slice(&place(start)?);
            }
            if i < last {
                let next = place(data.len())?;
                data[block + 6..block + 10].copy_from_slice(&next);
            }
        }
        let start = place(data.len())?;
        data[4..8].copy_from_slice(&start);
        data.extend_from_slice(&parts.text);
        Ok(File { data: Cow::Owned(data), version })
    }
}

/// Reads the pictures: how many, how long each is, and then all of them.
fn pictures<'a>(data: &'a [u8], at: usize, parts: &mut Parts<'a>, budget: &mut Budget) -> Result<(), Error> {
    let Some(count) = word(data, at) else {
        parts.damaged += 1;
        return Ok(());
    };
    let mut start = at + 2 + usize::from(count) * 4;
    for i in 0..usize::from(count) {
        budget.work(4)?;
        let Some(len) = long(data, at + 2 + i * 4) else {
            parts.damaged += 1;
            break;
        };
        let rest = data.get(start..).unwrap_or_default();
        parts.damaged += u32::from(rest.len() < len);
        budget.memory(size_of::<Cow<'_, [u8]>>())?;
        parts.pictures.push(Cow::Borrowed(&rest[..len.min(rest.len())]));
        start = start.saturating_add(len);
    }
    Ok(())
}

fn put_pictures(pictures: &[Cow<'_, [u8]>], data: &mut Vec<u8>) -> Result<(), Error> {
    let too_many = Error::DoesNotFit(What::Picture);
    data.extend(u16::try_from(pictures.len()).or(Err(too_many))?.to_le_bytes());
    for picture in pictures {
        data.extend(u32::try_from(picture.len()).or(Err(too_many))?.to_le_bytes());
    }
    pictures.iter().for_each(|picture| data.extend_from_slice(picture));
    Ok(())
}
