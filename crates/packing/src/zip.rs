//! ZIP files, which the documents of today's word processors are: a list of files, their parts, most of them deflated.
//!
//! As much of ZIP as such documents use (ECMA-376 part 2, annex B; OpenDocument 1.3 part 2): no files over several disks, no
//! passwords, one way to compress. A file whose list of contents is missing, because it was cut off, is read by the heads that its
//! parts have themselves.

use std::borrow::Cow;
use std::collections::HashMap;

use docmeleon_core::{Budget, Error, Limit, What};
use miniz_oxide::deflate::compress_to_vec;
use miniz_oxide::inflate::{TINFLStatus, decompress_to_vec_with_limit};

use crate::checksum::crc32;

const LOCAL: &[u8] = b"PK\x03\x04";
const CENTRAL: &[u8] = b"PK\x01\x02";
const END: &[u8] = b"PK\x05\x06";
/// What comes after this many parts is left out.
const MOST_PARTS: usize = 65_535;
/// The sizes are behind the part.
const SIZES_AFTER: u16 = 8;
const PASSWORD: u16 = 1;
/// The name is in UTF-8.
const UNICODE: u16 = 1 << 11;
const STORED: u16 = 0;
const DEFLATED: u16 = 8;
/// How well the parts are compressed, of 10.
const LEVEL: u8 = 6;

/// A part as the file has it.
#[derive(Clone, Debug)]
struct Entry {
    name: String,
    flags: u16,
    method: u16,
    crc: u32,
    /// How long it is in the file; None if only its own head is there and does not say so.
    packed: Option<usize>,
    /// Where its head starts.
    at: usize,
}

/// A ZIP file.
#[derive(Clone, Debug)]
pub struct Zip<'a> {
    data: &'a [u8],
    entries: Vec<Entry>,
    /// Their places by their plain names; of two with one name the first.
    places: HashMap<String, usize>,
    is_mended: bool,
}

/// What is in a part.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Part<'a> {
    /// Its bytes.
    pub data: Cow<'a, [u8]>,
    /// Whether it is all there and as it was written.
    pub is_whole: bool,
}

fn word(data: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes(data.get(at..at.checked_add(2)?)?.try_into().ok()?))
}

fn long(data: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(data.get(at..at.checked_add(4)?)?.try_into().ok()?))
}

fn find(data: &[u8], mark: &[u8]) -> Option<usize> {
    data.windows(mark.len()).position(|bytes| bytes == mark)
}

/// Whether bytes start as a ZIP file with something in it does.
pub fn is_zip(data: &[u8]) -> bool {
    data.starts_with(LOCAL)
}

/// Where the packed bytes of a file start that `gzip` made; none if it is no such file.
fn packed(data: &[u8]) -> Option<&[u8]> {
    let [0x1f, 0x8b, 8, flags, _, _, _, _, _, _, rest @ ..] = data else { return None };
    // Behind the head may stand more, the name of the file, a remark, and a sum of the head.
    let mut at =
        if flags & 4 != 0 { word(rest, 0).map_or(rest.len(), |len| usize::from(len) + 2) } else { 0 };
    for _ in 0..(flags >> 3 & 1) + (flags >> 4 & 1) {
        let name = rest.get(at..).unwrap_or_default();
        at += name.iter().position(|&byte| byte == 0).map_or(name.len(), |end| end + 1);
    }
    at += if flags & 2 != 0 { 2 } else { 0 };
    Some(rest.get(at..).unwrap_or_default())
}

/// What is in a file that `gzip` packed, as far as it can be read; none if it is no such file.
pub fn gunzip(data: &[u8], budget: &mut Budget) -> Result<Option<Vec<u8>>, Error> {
    let Some(packed) = packed(data) else { return Ok(None) };
    let (data, is_too_large) = unpack(packed, budget.memory_left());
    if is_too_large {
        return Err(Error::Limit(Limit::Memory));
    }
    budget.memory(data.len())?;
    Ok(Some(data))
}

/// The first bytes of what is in such a file, at most so many: enough to see what it is.
pub fn gunzip_start(data: &[u8], most: usize) -> Option<Vec<u8>> {
    Some(unpack(packed(data)?, most).0)
}

/// What packed bytes hold, as far as they can be read and there is room, and whether there is more.
fn unpack(packed: &[u8], most: usize) -> (Vec<u8>, bool) {
    match decompress_to_vec_with_limit(packed, most) {
        Ok(data) => (data, false),
        Err(error) if error.status == TINFLStatus::HasMoreOutput => (error.output, true),
        Err(error) => (what_was_read(error.output), false),
    }
}

/// What was read of damaged bytes: behind it stand the zeros of the room for more.
fn what_was_read(mut output: Vec<u8>) -> Vec<u8> {
    let end = output.iter().rposition(|&byte| byte != 0).map_or(0, |last| last + 1);
    output.truncate(end);
    output
}

/// What is in bytes that are packed with deflate and nothing around it, as far as they can be read, and whether that is all of it.
/// It is an error if it is more than there may be. What stands behind the packed bytes is left alone.
pub fn inflate(packed: &[u8], budget: &mut Budget) -> Result<(Vec<u8>, bool), Error> {
    budget.work(packed.len())?;
    let (data, is_whole) = match decompress_to_vec_with_limit(packed, budget.memory_left()) {
        Ok(data) => (data, true),
        Err(error) if error.status == TINFLStatus::HasMoreOutput => {
            // It was as much as there may be.
            budget.memory(error.output.len().saturating_add(1))?;
            return Err(Error::Limit(Limit::Memory));
        }
        Err(error) => (what_was_read(error.output), false),
    };
    budget.memory(data.len())?;
    budget.work(data.len())?;
    Ok((data, is_whole))
}

/// The name of a part as other parts are compared with it: from the file's root, and capitals make no difference.
pub fn plain_name(name: &str) -> String {
    name.trim_start_matches('/').replace('\\', "/").to_ascii_lowercase()
}

impl<'a> Zip<'a> {
    /// Takes a file, if it is one.
    pub fn open(data: &'a [u8], budget: &mut Budget) -> Result<Zip<'a>, Error> {
        if !is_zip(data) {
            return Err(Error::NotThisFormat);
        }
        budget.work(data.len())?;
        let listed = listed(data, budget)?.filter(|entries| !entries.is_empty());
        let is_mended = listed.is_none();
        let entries = match listed {
            Some(entries) => entries,
            None => found(data, budget)?,
        };
        let mut places = HashMap::with_capacity(entries.len());
        for (i, entry) in entries.iter().enumerate() {
            places.entry(plain_name(&entry.name)).or_insert(i);
        }
        Ok(Zip { data, entries, places, is_mended })
    }

    /// Whether the list of contents was missing, and the parts were found by themselves.
    pub fn is_mended(&self) -> bool {
        self.is_mended
    }

    /// The names of the parts as they are in the file, in its order.
    pub fn names(&self) -> impl Iterator<Item = &str> {
        self.entries.iter().map(|entry| &entry.name[..])
    }

    /// Whether there is a part with this name, whatever its capitals.
    pub fn has(&self, name: &str) -> bool {
        self.places.contains_key(&plain_name(name))
    }

    /// Whether a part needs a password.
    pub fn is_locked(&self) -> bool {
        self.entries.iter().any(|entry| entry.flags & PASSWORD != 0)
    }

    /// A part by its name; none if there is none, or it cannot be read at all.
    pub fn part(&self, name: &str, budget: &mut Budget) -> Result<Option<Part<'a>>, Error> {
        match self.places.get(&plain_name(name)) {
            Some(&at) => self.unpack(&self.entries[at], budget),
            None => Ok(None),
        }
    }

    fn unpack(&self, entry: &Entry, budget: &mut Budget) -> Result<Option<Part<'a>>, Error> {
        let packed = || {
            let head = self.data.get(entry.at..).filter(|head| head.starts_with(LOCAL))?;
            let start = 30 + usize::from(word(head, 26)?) + usize::from(word(head, 28)?);
            head.get(start..)
        };
        let Some(rest) = packed().filter(|_| entry.flags & PASSWORD == 0) else { return Ok(None) };
        let packed = &rest[..entry.packed.unwrap_or(rest.len()).min(rest.len())];
        let (data, is_whole) = match entry.method {
            STORED => {
                budget.work(packed.len())?;
                (Cow::Borrowed(packed), entry.packed == Some(packed.len()))
            }
            DEFLATED => {
                let (bytes, is_whole) = inflate(packed, budget)?;
                (Cow::Owned(bytes), is_whole)
            }
            _ => return Ok(None),
        };
        let is_whole = is_whole && (entry.packed.is_none() || crc32(&data) == entry.crc);
        Ok(Some(Part { data, is_whole }))
    }
}

/// The parts by the list at the file's end.
fn listed(data: &[u8], budget: &mut Budget) -> Result<Option<Vec<Entry>>, Error> {
    // A note of up to 65535 bytes may stand behind the end's record.
    let from = data.len().saturating_sub(22 + 0xffff);
    let end = data[from..].windows(4).rposition(|bytes| bytes == END).map(|end| from + end);
    let Some((count, at)) = end.and_then(|end| Some((word(data, end + 10)?, long(data, end + 16)?))) else {
        return Ok(None);
    };
    let (is_open, count) = (count == 0xffff, usize::from(count));
    // Files of more than four gigabytes say it elsewhere, and so do some programs whatever the size: then the list is the one
    // that starts with the first part.
    let is_list = |at: usize| data.get(at..).is_some_and(|rest| rest.starts_with(CENTRAL));
    let Some(mut at) = Some(at as usize).filter(|&at| is_list(at)).or_else(|| find(data, CENTRAL)) else {
        return Ok(None);
    };
    let mut entries = Vec::new();
    while entries.len() < MOST_PARTS && (is_open || entries.len() < count) {
        let Some((entry, next)) = data.get(at..).and_then(entry) else { break };
        budget.memory(2 * (size_of::<Entry>() + entry.name.len()))?;
        entries.push(entry);
        at += next;
    }
    // A list that was cut off is no better than none.
    Ok((entries.len() == count || is_open).then_some(entries))
}

/// A part in the list, and how long that record is.
fn entry(record: &[u8]) -> Option<(Entry, usize)> {
    if !record.starts_with(CENTRAL) {
        return None;
    }
    let [name, extra, note] = [28, 30, 32].map(|at| word(record, at).map(usize::from));
    let end = 46 + name?;
    let entry = Entry {
        name: String::from_utf8_lossy(record.get(46..end)?).into_owned(),
        flags: word(record, 8)?,
        method: word(record, 10)?,
        crc: long(record, 16)?,
        packed: Some(long(record, 20)? as usize),
        at: long(record, 42)? as usize,
    };
    Some((entry, end + extra? + note?))
}

/// The parts by their own heads.
fn found(data: &[u8], budget: &mut Budget) -> Result<Vec<Entry>, Error> {
    let mut entries = Vec::new();
    let mut at = 0;
    while entries.len() < MOST_PARTS
        && let Some(next) = data.get(at..).and_then(|rest| find(rest, LOCAL))
    {
        at += next;
        let head = &data[at..];
        let word = |i| word(head, i);
        let (Some(flags), Some(method), Some(crc), Some(packed), Some(name)) =
            (word(6), word(8), long(head, 14), long(head, 18), word(26))
        else {
            break;
        };
        let Some(bytes) = head.get(30..30 + usize::from(name)) else { break };
        let packed = (flags & SIZES_AFTER == 0).then_some(packed as usize);
        let name = String::from_utf8_lossy(bytes).into_owned();
        budget.memory(2 * (size_of::<Entry>() + name.len()))?;
        entries.push(Entry { name, flags, method, crc, packed, at });
        at += 30 + bytes.len();
        // What is in a part may look like a head.
        at = at.saturating_add(packed.unwrap_or(0)).min(data.len());
    }
    Ok(entries)
}

/// Makes a ZIP file. All its parts have the same date, the first there is, so that the same document gives the same file.
#[derive(Debug, Default)]
pub struct Writer {
    out: Vec<u8>,
    list: Vec<u8>,
    count: usize,
}

impl Writer {
    /// Adds a part, deflated if that makes it smaller.
    pub fn add(&mut self, name: &str, data: &[u8]) {
        let deflated = compress_to_vec(data, LEVEL);
        if deflated.len() < data.len() {
            self.put(name, data, DEFLATED, &deflated);
        } else {
            self.store(name, data);
        }
    }

    /// Adds a part as it is.
    pub fn store(&mut self, name: &str, data: &[u8]) {
        self.put(name, data, STORED, data);
    }

    fn put(&mut self, name: &str, data: &[u8], method: u16, packed: &[u8]) {
        // Version 2.0; the first of January 1980. What is too long is found at the end.
        let flags = if name.is_ascii() { 0 } else { UNICODE };
        let mut fields = Vec::with_capacity(26);
        for n in [20, flags, method, 0, 0x21] {
            fields.extend(n.to_le_bytes());
        }
        for n in [crc32(data), packed.len() as u32, data.len() as u32] {
            fields.extend(n.to_le_bytes());
        }
        fields.extend((name.len() as u16).to_le_bytes());
        fields.extend([0, 0]);
        let at = self.out.len() as u32;
        for bytes in [LOCAL, &fields, name.as_bytes(), packed] {
            self.out.extend(bytes);
        }
        for bytes in [CENTRAL, &[20, 0], &fields, &[0; 10], &at.to_le_bytes(), name.as_bytes()] {
            self.list.extend(bytes);
        }
        self.count += 1;
    }

    /// The file. An error if it has more parts than a file can have, or is larger.
    pub fn finish(mut self) -> Result<Vec<u8>, Error> {
        let too_large = |_| Error::DoesNotFit(What::Unknown);
        let count = u16::try_from(self.count).ok().filter(|&count| count < 0xffff);
        let count = count.ok_or(Error::DoesNotFit(What::Unknown))?.to_le_bytes();
        let at = u32::try_from(self.out.len()).map_err(too_large)?;
        let len = u32::try_from(self.list.len()).map_err(too_large)?;
        self.out.extend(&self.list);
        for bytes in [END, &[0; 4], &count, &count, &len.to_le_bytes(), &at.to_le_bytes(), &[0, 0]] {
            self.out.extend(bytes);
        }
        Ok(self.out)
    }
}

#[cfg(test)]
mod tests {
    use docmeleon_core::Limits;

    use super::*;

    fn budget() -> Budget {
        Budget::new(&Limits::default())
    }

    fn open(data: &[u8]) -> Zip<'_> {
        Zip::open(data, &mut budget()).unwrap()
    }

    fn part<'a>(zip: &Zip<'a>, name: &str) -> Option<Part<'a>> {
        zip.part(name, &mut budget()).unwrap()
    }

    fn two_parts() -> Vec<u8> {
        let mut zip = Writer::default();
        zip.store("[Content_Types].xml", b"<Types/>");
        zip.add("word/document.xml", &b"alpha bravo ".repeat(1000));
        zip.finish().unwrap()
    }

    #[test]
    fn bytes_that_are_only_packed() {
        let mut packed = compress_to_vec(&b"alpha ".repeat(500), LEVEL);
        let whole = packed.len();
        packed.extend(b"behind it");
        assert_eq!(inflate(&packed, &mut budget()).unwrap(), (b"alpha ".repeat(500), true));
        let (start, is_whole) = inflate(&packed[..whole / 2], &mut budget()).unwrap();
        assert!(!is_whole && b"alpha ".repeat(500).starts_with(&start));
        let little = Limits { memory: 2999, ..Limits::default() };
        assert_eq!(inflate(&packed, &mut Budget::new(&little)), Err(Error::Limit(Limit::Memory)));
    }

    #[test]
    fn what_is_written_reads_back() {
        let file = two_parts();
        assert!(file.len() < 600);
        let zip = open(&file);
        assert!(!zip.is_mended() && !zip.is_locked());
        assert_eq!(zip.names().collect::<Vec<_>>(), ["[Content_Types].xml", "word/document.xml"]);
        assert!(zip.has("/Word/document.xml") && !zip.has("word"));
        let text = part(&zip, "/word/Document.xml").unwrap();
        assert!(text.is_whole && text.data == b"alpha bravo ".repeat(1000));
        assert_eq!(part(&zip, "[Content_Types].xml").unwrap().data, &b"<Types/>"[..]);
        assert_eq!(part(&zip, "word/styles.xml"), None);
        for no in [&b"PK"[..], b""] {
            assert_eq!(Zip::open(no, &mut budget()).err(), Some(Error::NotThisFormat));
        }
        let mut zip = Writer::default();
        zip.add("Übersicht", b"a");
        let file = zip.finish().unwrap();
        assert_eq!(open(&file).names().collect::<Vec<_>>(), ["Übersicht"]);
    }

    #[test]
    fn a_file_that_was_cut_off_is_read_by_its_parts() {
        let file = two_parts();
        let list = find(&file, CENTRAL).unwrap();
        let zip = open(&file[..list + 60]);
        assert!(zip.is_mended());
        assert_eq!(part(&zip, "word/document.xml").unwrap().data.len(), 12_000);
        let cut = part(&open(&file[..list - 10]), "word/document.xml").unwrap();
        assert!(!cut.is_whole && cut.data.starts_with(b"alpha"));
        // A letter that is another one in the file.
        let mut wrong = file.clone();
        let at = find(&wrong, b"<Types/>").unwrap();
        wrong[at + 1] = b'X';
        assert!(!part(&open(&wrong), "[content_types].xml").unwrap().is_whole);
        // Damage anywhere does no harm.
        for at in 0..file.len() {
            for byte in [0, 0xff, file[at] ^ 0x10] {
                let mut file = file.clone();
                file[at] = byte;
                if let Ok(zip) = Zip::open(&file, &mut budget()) {
                    for name in zip.names() {
                        part(&zip, name);
                    }
                }
            }
        }
    }

    #[test]
    fn a_small_file_does_not_fill_the_memory() {
        let mut zip = Writer::default();
        zip.add("a", &vec![b'a'; 20 << 20]);
        let file = zip.finish().unwrap();
        assert!(file.len() < 50_000);
        let limits = Limits { memory: 10 << 20, ..Limits::default() };
        let mut budget = Budget::new(&limits);
        let zip = Zip::open(&file, &mut budget).unwrap();
        assert_eq!(zip.part("a", &mut budget), Err(Error::Limit(Limit::Memory)));
    }

    #[test]
    fn a_file_packed_by_itself() {
        let mut file = vec![0x1f, 0x8b, 8, 0b1000, 0, 0, 0, 0, 0, 3];
        file.extend(b"a.wmf\0");
        file.extend(compress_to_vec(&b"alpha ".repeat(100), 6));
        file.extend([0; 8]);
        assert_eq!(gunzip(&file, &mut budget()).unwrap().unwrap(), b"alpha ".repeat(100));
        assert_eq!(gunzip(b"PK", &mut budget()), Ok(None));
        assert_eq!(gunzip_start(&file, 8).unwrap(), b"alpha al");
        let cut = gunzip_start(&file[..file.len() - 10], 9000).unwrap();
        assert!(b"alpha ".repeat(100).starts_with(&cut), "{cut:?}");
        assert_eq!(gunzip_start(b"PK", 8), None);
        for end in 0..file.len() {
            gunzip(&file[..end], &mut budget()).unwrap();
        }
        assert!(gunzip(&file, &mut Budget::new(&Limits { memory: 100, ..Limits::default() })).is_err());
    }

    #[test]
    fn too_many_parts() {
        let mut zip = Writer::default();
        (0..0xffff).for_each(|_| zip.store("a", b""));
        assert!(zip.finish().is_err());
    }
}
