//! A file: its head, the resources and the text.

use std::borrow::Cow;

use docmeleon_core::{Budget, Error, Limits};

/// How a file of WordPerfect Corporation starts, and how one of its word processor for the Macintosh goes on after the place of the
/// text.
const MAGIC: [u8; 4] = *b"\xffWPC";
const KIND: [u8; 2] = [1, 0x2c];
/// The head. After it come the resources, if there are any, up to the text.
const HEAD: usize = 16;
/// How long the start of the resources is, that of their list and an entry of each of its two parts.
const FORK: usize = 16;
const MAP: usize = 28;
const TYPE: usize = 8;
const ENTRY: usize = 12;

/// Whether the bytes start as a document of WordPerfect for the Macintosh does.
pub fn is_wordperfect(data: &[u8]) -> bool {
    data.starts_with(&MAGIC) && data.get(8..10) == Some(&KIND) && matches!(data.get(10), Some(2..=4))
}

/// A file, of which only the head is looked at; [`File::parts`] goes on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct File<'a> {
    data: Cow<'a, [u8]>,
}

/// What is in a file.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Parts<'a> {
    /// What stands before the text: the page setup, pictures, macros, styles.
    pub resources: Vec<Resource<'a>>,
    /// The text, for [`codes`](super::codes()).
    pub text: &'a [u8],
    /// The file does not go on up to its text.
    pub is_damaged: bool,
}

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

impl<'a> File<'a> {
    /// Takes a file, if it is one of WordPerfect for the Macintosh.
    pub fn parse(data: &'a [u8]) -> Result<File<'a>, Error> {
        if !is_wordperfect(data) {
            return Err(Error::NotThisFormat);
        }
        // Those that all of WordPerfect Corporation's files have for the one of a password.
        if data.get(12..14).is_some_and(|key| key != [0, 0]) {
            return Err(Error::Protected);
        }
        Ok(File { data: Cow::Borrowed(data) })
    }

    /// The bytes of the file.
    pub fn to_bytes(&self) -> Vec<u8> {
        self.data.to_vec()
    }

    /// What is in the file. Resources that cannot be read are not among them.
    pub fn parts(&self, limits: &Limits) -> Result<Parts<'_>, Error> {
        let mut parts = Parts::default();
        let start = self.data.get(4..).and_then(<[u8]>::first_chunk).map(|bytes| u32::from_le_bytes(*bytes));
        let start = start.and_then(|start| usize::try_from(start).ok());
        if let Some(start) = start.filter(|&start| start >= HEAD)
            && let Some((before, text)) = self.data.split_at_checked(start)
        {
            parts.resources = resources(&before[HEAD..], &mut Budget::new(limits))?;
            parts.text = text;
        } else {
            parts.is_damaged = true;
        }
        Ok(parts)
    }
}

impl<'a> Parts<'a> {
    /// The resource of a kind with a number.
    pub fn resource(&self, kind: &[u8; 4], number: u16) -> Option<&'a [u8]> {
        self.resources
            .iter()
            .find(|resource| resource.kind == *kind && resource.number == number)
            .map(|resource| resource.data)
    }
}

/// The resources of a Macintosh file, as Apple's Inside Macintosh describes them: where their data and their list are, the data, and
/// the list, with a part for the kinds and one for the resources of each kind.
fn resources<'a>(fork: &'a [u8], budget: &mut Budget) -> Result<Vec<Resource<'a>>, Error> {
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
