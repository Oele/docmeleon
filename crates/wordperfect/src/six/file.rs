//! The parts of a file: a prefix with packets, and the text.
//!
//! The prefix starts with sixteen bytes that every file of WordPerfect Corporation has: which program and what kind of file, where the
//! text starts, and where the index is. The index says of each packet what kind it is and where its data are: fonts, styles, lines,
//! texts of notes, pictures. Codes in the text name a packet by its place in the index.
//!
//! WordPerfect 7 and later can put all this in an OLE file, next to the objects of other programs.

use std::borrow::Cow;

use docmeleon_core::{Budget, Error, Limits, What};
use docmeleon_packing::ole::{Ole, is_ole};

/// How the file starts, and where its length stands.
const HEAD: usize = 16;
const LENGTH: usize = 20;
/// Where WordPerfect itself puts the index, and how long an entry is.
const INDEX: usize = 0x200;
const ENTRY: usize = 14;
/// The start of the index says that it is one.
const IS_INDEX: u8 = 2;

fn word(data: &[u8], at: usize) -> Option<u16> {
    data.get(at..at.checked_add(2)?).map(|b| u16::from_le_bytes([b[0], b[1]]))
}

fn long(data: &[u8], at: usize) -> Option<usize> {
    data.get(at..at.checked_add(4)?).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as usize)
}

/// A file, of which only the start is looked at; [`File::parts`] goes on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct File<'a> {
    data: Cow<'a, [u8]>,
    /// The OLE file that it is in, if it is in one.
    around: Option<&'a [u8]>,
}

/// What is in a file.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Parts<'a> {
    /// The packets of the prefix. The first one has number 1.
    pub packets: Vec<Packet<'a>>,
    /// The text, for [`codes`](super::codes).
    pub text: Cow<'a, [u8]>,
    /// How many things in the prefix are damaged.
    pub damaged: u32,
}

/// Something in the prefix.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Packet<'a> {
    /// What it is: 0 nothing, 8 a text, 0x12 the summary, 0x30 a style, 0x55 a font, and so on.
    pub kind: u8,
    /// Whether its data start with the numbers of other packets, and with texts. Bits 2 and 3 say how it is counted.
    pub flags: u8,
    /// How many codes and packets name it, and how many of those do not show.
    pub uses: [u16; 2],
    /// Its data.
    pub data: Cow<'a, [u8]>,
}

/// The flags of a packet.
pub(super) const HAS_CHILDREN: u8 = 1;
pub(super) const HAS_TEXTS: u8 = 2;

impl Packet<'_> {
    /// The numbers of the packets that go with this one.
    pub fn children(&self) -> impl Iterator<Item = u16> {
        let count = if self.flags & HAS_CHILDREN == 0 { 0 } else { word(&self.data, 0).unwrap_or(0) };
        let all = self.data.get(2..).unwrap_or_default().as_chunks::<2>().0;
        all.iter().take(count.into()).map(|&b| u16::from_le_bytes(b))
    }

    /// What comes after those.
    pub fn after_children(&self) -> &[u8] {
        let from = if self.flags & HAS_CHILDREN == 0 {
            0
        } else {
            2 + 2 * usize::from(word(&self.data, 0).unwrap_or(0))
        };
        self.data.get(from..).unwrap_or_default()
    }

    /// The texts that are in it, for [`codes`](super::codes).
    pub fn texts(&self) -> impl Iterator<Item = &[u8]> {
        let head = if self.flags & HAS_TEXTS == 0 { &[] } else { self.after_children() };
        let mut at = long(head, 2).unwrap_or(0);
        (0..usize::from(word(head, 0).unwrap_or(0))).map_while(move |i| {
            let len = long(head, 6 + 4 * i)?;
            let text = self.data.get(at..)?;
            at = at.saturating_add(len);
            Some(&text[..len.min(text.len())])
        })
    }

    /// A packet with one text.
    pub fn of_text(text: &[u8]) -> Packet<'static> {
        let mut data = vec![1, 0, 10, 0, 0, 0];
        data.extend((text.len() as u32).to_le_bytes());
        data.extend_from_slice(text);
        Packet { kind: 8, flags: HAS_TEXTS, uses: [1, 0], data: Cow::Owned(data) }
    }
}

/// The document in an OLE file.
fn stream_in(data: &[u8]) -> Result<Cow<'_, [u8]>, Error> {
    let mut budget = Budget::new(&Limits::default());
    let ole = Ole::open(data, &mut budget)?;
    // It may be in a storage.
    let is_document = |name: &&str| name.rsplit('/').next() == Some("PerfectOffice_MAIN");
    let name = ole.names().find(is_document).ok_or(Error::NotThisFormat)?;
    let stream = ole.stream(name, &mut budget)?.ok_or(Error::NotThisFormat)?;
    Ok(stream.data)
}

/// Whether the bytes are a document of WordPerfect 6 or later, not looking further than its first bytes.
pub fn is_wordperfect(data: &[u8]) -> bool {
    matches!(File::parse(data), Ok(_) | Err(Error::Protected))
}

impl<'a> File<'a> {
    /// Takes a file, if it is a document of WordPerfect 6 or later.
    pub fn parse(data: &'a [u8]) -> Result<File<'a>, Error> {
        let around = is_ole(data).then_some(data);
        let data = match around {
            // As WordPerfect 7 and later save one with objects of other programs.
            Some(data) => stream_in(data)?,
            None => Cow::Borrowed(data),
        };
        let head =
            data.get(..HEAD).filter(|head| head.starts_with(b"\xffWPC")).ok_or(Error::NotThisFormat)?;
        // A file of the program WordPerfect that is a document.
        if head[8..10] != [1, 10] {
            return Err(Error::NotThisFormat);
        }
        if head[10] != 2 {
            return Err(Error::UnsupportedVersion);
        }
        if head[12..14] == [0, 0] { Ok(File { data, around }) } else { Err(Error::Protected) }
    }

    /// The bytes of the file.
    pub fn to_bytes(&self) -> Vec<u8> {
        self.around.unwrap_or(&self.data).to_vec()
    }

    /// Takes the file apart. What is damaged is as long as the file goes, or left out, and counted.
    pub fn parts(&self, limits: &Limits) -> Result<Parts<'_>, Error> {
        let (data, mut budget) = (&self.data[..], Budget::new(limits));
        let mut parts = Parts::default();
        let start = long(data, 4).unwrap_or(0);
        // The first files of WordPerfect 6.0 have the index right after the start.
        let index = usize::from(word(data, 14).unwrap_or(0)).max(HEAD);
        // The file may be longer than it says, with what some way to send it put after it.
        let end = if index > LENGTH { long(data, LENGTH).unwrap_or(0) } else { 0 };
        let end = if (start + 1..=data.len()).contains(&end) { end } else { data.len() };
        if (HEAD..=end).contains(&start) {
            parts.text = Cow::Borrowed(&data[start..end]);
        } else {
            parts.damaged += 1;
        }
        if data.get(index) != Some(&IS_INDEX) {
            parts.damaged += u32::from(start > INDEX);
            return Ok(parts);
        }
        for number in 1..usize::from(word(data, index + 2).unwrap_or(0)) {
            budget.work(ENTRY)?;
            budget.memory(size_of::<Packet<'_>>())?;
            let Some(entry) = data.get(index + number * ENTRY..).and_then(|rest| rest.get(..ENTRY)) else {
                parts.damaged += 1;
                break;
            };
            let (len, place) = (long(entry, 6).unwrap_or(0), long(entry, 10).unwrap_or(0));
            let rest = if len == 0 { &[] } else { data.get(place..).unwrap_or_default() };
            parts.damaged += u32::from(rest.len() < len);
            let uses = [word(entry, 2).unwrap_or(0), word(entry, 4).unwrap_or(0)];
            let data = Cow::Borrowed(&rest[..len.min(rest.len())]);
            parts.packets.push(Packet { kind: entry[1], flags: entry[0], uses, data });
        }
        Ok(parts)
    }

    /// A file with these parts.
    pub fn from_parts(parts: &Parts<'_>) -> Result<File<'static>, Error> {
        let too_many = Error::DoesNotFit(What::Own);
        let place = |at: usize| u32::try_from(at).map(u32::to_le_bytes).or(Err(too_many));
        let mut data = b"\xffWPC\0\0\0\0\x01\x0a\x02\x01\0\0\x00\x02\x05".to_vec();
        let count = parts.packets.len() + 1;
        data.resize(INDEX + count * ENTRY, 0);
        data[INDEX] = IS_INDEX;
        let count = u16::try_from(count).or(Err(too_many))?;
        data[INDEX + 2..INDEX + 4].copy_from_slice(&count.to_le_bytes());
        for (i, packet) in parts.packets.iter().enumerate() {
            let at = INDEX + (i + 1) * ENTRY;
            let (len, start) = (place(packet.data.len())?, place(data.len())?);
            data[at..at + 2].copy_from_slice(&[packet.flags, packet.kind]);
            data[at + 2..at + 4].copy_from_slice(&packet.uses[0].to_le_bytes());
            data[at + 4..at + 6].copy_from_slice(&packet.uses[1].to_le_bytes());
            data[at + 6..at + 10].copy_from_slice(&len);
            data[at + 10..at + 14].copy_from_slice(&start);
            data.extend_from_slice(&packet.data);
        }
        let start = place(data.len())?;
        data[4..8].copy_from_slice(&start);
        data.extend_from_slice(&parts.text);
        let end = place(data.len())?;
        data[LENGTH..LENGTH + 4].copy_from_slice(&end);
        Ok(File { data: Cow::Owned(data), around: None })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parts_stay_the_same() {
        let font = Packet { kind: 0x55, flags: 0, uses: [2, 0], data: Cow::Borrowed(b"font") };
        let nothing = Packet::default();
        let mut style = vec![1, 0, 1, 0, 2, 0, 18, 0, 0, 0, 3, 0, 0, 0, 1, 0, 0, 0];
        style.extend(b"abcd");
        let style = Packet { kind: 0x30, flags: 3, uses: [1, 0], data: Cow::Owned(style) };
        assert_eq!(style.children().collect::<Vec<_>>(), [1]);
        assert_eq!(style.texts().collect::<Vec<_>>(), [&b"abc"[..], b"d"]);
        let text = Packet::of_text(b"Hello");
        assert_eq!(text.texts().collect::<Vec<_>>(), [b"Hello"]);
        assert_eq!(text.children().count(), 0);
        let parts =
            Parts { packets: vec![font, nothing, style, text], text: Cow::Borrowed(b"Hi\xcc"), damaged: 0 };
        let file = File::from_parts(&parts).unwrap();
        let bytes = file.to_bytes();
        assert_eq!(File::parse(&bytes).unwrap().parts(&Limits::default()).unwrap(), parts);
        // What comes after the end that the file says is not of it.
        let longer = [&bytes[..], b"\x1a\x1a"].concat();
        assert_eq!(File::parse(&longer).unwrap().parts(&Limits::default()).unwrap(), parts);
    }
}
