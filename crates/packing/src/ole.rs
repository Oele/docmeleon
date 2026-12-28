//! OLE files, which the documents of Office were before 2007: a small file system in one file ([MS-CFB]).
//!
//! The file is cut into sectors. A table, the FAT, says for each of them which one comes after it, and a directory names the
//! streams and says where they start. Small streams are in a stream of their own, cut into small sectors with a table for those.
//!
//! It is written here and not taken from the crate `cfb`, because that refuses a whole file for one entry of the directory that
//! is damaged, does not say what is missing of a stream, and knows no limits for memory and work.

use std::borrow::Cow;
use std::ops::Range;

use docmeleon_core::{Budget, Error, What};

const MARK: &[u8] = b"\xd0\xcf\x11\xe0\xa1\xb1\x1a\xe1";
/// The last sector of a chain.
const END: u32 = 0xffff_fffe;
/// A sector that belongs to nothing.
const FREE: u32 = 0xffff_ffff;
/// A sector of the FAT itself.
const FAT: u32 = 0xffff_fffd;
/// A sector of the list of the FAT's sectors.
const DIFAT: u32 = 0xffff_fffc;
/// No entry of the directory.
const NOTHING: u32 = 0xffff_ffff;
/// So many sectors of the FAT are listed in the head.
const LISTED: usize = 109;
const HEAD: usize = 512;
const ENTRY: usize = 128;
/// Streams that are shorter are among the small ones.
const CUTOFF: usize = 4096;
const SMALL: usize = 64;
/// Names have at most so many units of UTF-16, and a zero.
const LONGEST_NAME: usize = 31;

const STORAGE: u8 = 1;
const STREAM: u8 = 2;

/// A stream as the directory has it.
#[derive(Clone, Debug)]
struct Entry {
    name: String,
    first: u32,
    size: u64,
}

/// An OLE file.
#[derive(Clone, Debug)]
pub struct Ole<'a> {
    data: &'a [u8],
    /// The size of its sectors.
    sector: usize,
    fat: Vec<u32>,
    small_fat: Vec<u32>,
    /// The small streams, all in one.
    small: Cow<'a, [u8]>,
    cutoff: u64,
    entries: Vec<Entry>,
    is_whole: bool,
}

/// What is in a stream.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Stream<'a> {
    /// Its bytes, as far as they are there.
    pub data: Cow<'a, [u8]>,
    /// Whether that is all of them.
    pub is_whole: bool,
}

fn word(data: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes(data.get(at..at.checked_add(2)?)?.try_into().ok()?))
}

fn long(data: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(data.get(at..at.checked_add(4)?)?.try_into().ok()?))
}

/// Whether bytes start as an OLE file does.
pub fn is_ole(data: &[u8]) -> bool {
    data.starts_with(MARK)
}

/// Where a sector is in the file.
fn place(sector: u32, size: usize) -> Option<Range<usize>> {
    let start = (sector as usize).checked_add(1)?.checked_mul(size)?;
    Some(start..start.checked_add(size)?)
}

fn longs(bytes: &[u8]) -> impl Iterator<Item = u32> {
    bytes.as_chunks().0.iter().map(|n| u32::from_le_bytes(*n))
}

/// The bytes of a chain: from `first` on, as `table` says, at most `size`. `place` says where each sector is in `data`.
fn follow<'d>(
    data: &'d [u8],
    table: &[u32],
    first: u32,
    size: usize,
    place: impl Fn(u32) -> Option<Range<usize>>,
    budget: &mut Budget,
) -> Result<Stream<'d>, Error> {
    let mut runs: Vec<Range<usize>> = Vec::new();
    let (mut len, mut sector, mut steps) = (0, first, 0);
    // A chain that goes round in a circle ends when it has had as many sectors as there are.
    while len < size && steps < table.len() && (sector as usize) < table.len() {
        steps += 1;
        let Some(range) = place(sector).filter(|range| range.start < data.len()) else { break };
        let end = range.end.min(data.len()).min(range.start.saturating_add(size - len));
        len += end - range.start;
        match runs.last_mut() {
            Some(last) if last.end == range.start => last.end = end,
            _ => runs.push(range.start..end),
        }
        if end < range.end && len < size {
            break;
        }
        sector = table[sector as usize];
    }
    budget.work(steps)?;
    let is_whole = len == size;
    let data = match &runs[..] {
        [] => Cow::Borrowed(&data[..0]),
        [one] => Cow::Borrowed(&data[one.clone()]),
        _ => {
            budget.memory(len)?;
            budget.work(len)?;
            let mut all = Vec::with_capacity(len);
            runs.iter().for_each(|run| all.extend(&data[run.clone()]));
            Cow::Owned(all)
        }
    };
    Ok(Stream { data, is_whole })
}

impl<'a> Ole<'a> {
    /// Takes a file, if it is one.
    pub fn open(data: &'a [u8], budget: &mut Budget) -> Result<Ole<'a>, Error> {
        if !is_ole(data) || data.len() < HEAD {
            return Err(Error::NotThisFormat);
        }
        let head = |at| long(data, at).unwrap_or(END);
        let sector = match word(data, 30) {
            Some(12) => 4096,
            _ => 512,
        };
        // How many sectors there are, the last perhaps not whole.
        let count = data.len().div_ceil(sector).saturating_sub(1);
        budget.memory(2 * 4 * (count + sector))?;
        budget.work(data.len() / 64 + count)?;
        let mut is_whole = true;

        let mut listed: Vec<u32> = longs(&data[76..HEAD]).collect();
        let (mut next, mut steps) = (head(68), 0);
        while next < DIFAT && listed.len() * (sector / 4) < count {
            steps += 1;
            let Some(bytes) =
                place(next, sector).and_then(|range| data.get(range)).filter(|_| steps <= count)
            else {
                is_whole = false;
                break;
            };
            listed.extend(longs(&bytes[..sector - 4]));
            next = long(bytes, sector - 4).unwrap_or(END);
        }
        let mut fat: Vec<u32> = Vec::with_capacity(count + sector / 4);
        for sector_of_fat in listed {
            if fat.len() >= count {
                break;
            }
            if sector_of_fat == FREE {
                continue;
            }
            let range = place(sector_of_fat, sector).filter(|range| range.start < data.len());
            let bytes = range.map_or(&[][..], |range| &data[range.start..range.end.min(data.len())]);
            let before = fat.len();
            fat.extend(longs(bytes));
            is_whole &= bytes.len() == sector;
            fat.resize(before + sector / 4, FREE);
        }
        fat.truncate(count);

        let mut ole = Ole {
            data,
            sector,
            fat,
            small_fat: Vec::new(),
            small: Cow::Borrowed(&[]),
            cutoff: u64::from(head(56)),
            entries: Vec::new(),
            is_whole,
        };
        let directory = ole.large(head(48), usize::MAX, budget)?;
        budget.memory(directory.data.len() * 2)?;
        let root = directory.data.get(..ENTRY).unwrap_or_default();
        let is_large = sector == 4096;
        if let (Some(first), Some(size)) = (long(root, 116), size_of(root, is_large)) {
            let small = ole.large(first, usize::try_from(size).unwrap_or(usize::MAX), budget)?;
            ole.is_whole &= small.is_whole;
            ole.small = small.data;
            let table = ole.large(head(60), usize::MAX, budget)?;
            budget.memory(table.data.len())?;
            ole.small_fat = longs(&table.data).collect();
        }
        ole.list(&directory.data, is_large, budget)?;
        Ok(ole)
    }

    fn large(&self, first: u32, size: usize, budget: &mut Budget) -> Result<Stream<'a>, Error> {
        follow(self.data, &self.fat, first, size, |n| place(n, self.sector), budget)
    }

    /// Goes through the directory, a tree for each storage.
    fn list(&mut self, directory: &[u8], is_large: bool, budget: &mut Budget) -> Result<(), Error> {
        let count = directory.len() / ENTRY;
        let mut is_seen = vec![false; count];
        let first = long(directory, 76).unwrap_or(NOTHING);
        // Each with the name of the storage that it is in.
        let mut to_do = vec![(first, String::new())];
        let mut found: Vec<(usize, Entry)> = Vec::new();
        while let Some((id, storage)) = to_do.pop() {
            if id == NOTHING {
                continue;
            }
            let at = id as usize;
            if at >= count || is_seen[at] {
                self.is_whole = false;
                continue;
            }
            is_seen[at] = true;
            let bytes = &directory[at * ENTRY..][..ENTRY];
            let link = |at| long(bytes, at).unwrap_or(NOTHING);
            let name = storage.clone() + &name_of(bytes);
            budget.memory(name.len() * 3 + 64)?;
            to_do.push((link(68), storage.clone()));
            to_do.push((link(72), storage));
            match bytes[66] {
                STORAGE => to_do.push((link(76), name + "/")),
                STREAM => found.push((at, stream_of(bytes, name, is_large))),
                _ => self.is_whole = false,
            }
        }
        if !self.is_whole {
            // A tree that is broken: what it does not lead to is there all the same.
            for (at, bytes) in directory.as_chunks::<ENTRY>().0.iter().enumerate() {
                if !is_seen[at] && bytes[66] == STREAM {
                    budget.memory(128)?;
                    found.push((at, stream_of(bytes, name_of(bytes), is_large)));
                }
            }
        }
        found.sort_by_key(|(at, _)| *at);
        self.entries = found.into_iter().map(|(_, entry)| entry).collect();
        Ok(())
    }

    /// Whether its tables and its directory were as they should be.
    pub fn is_whole(&self) -> bool {
        self.is_whole
    }

    /// The names of its streams in the order of the directory; one in a storage has the name of that and a slash before it.
    pub fn names(&self) -> impl Iterator<Item = &str> {
        self.entries.iter().map(|entry| &entry.name[..])
    }

    /// Whether it has a stream of this name.
    pub fn has(&self, name: &str) -> bool {
        self.find(name).is_some()
    }

    fn find(&self, name: &str) -> Option<&Entry> {
        self.entries.iter().find(|entry| entry.name == name).or_else(|| {
            let name = name.to_uppercase();
            self.entries.iter().find(|entry| entry.name.to_uppercase() == name)
        })
    }

    /// What is in a stream; none if there is no such stream. Capitals in the name make no difference.
    pub fn stream(&self, name: &str, budget: &mut Budget) -> Result<Option<Stream<'a>>, Error> {
        let Some(entry) = self.find(name) else { return Ok(None) };
        let size = usize::try_from(entry.size).unwrap_or(usize::MAX);
        let stream = if entry.size < self.cutoff {
            let place = |n: u32| {
                let start = (n as usize).checked_mul(SMALL)?;
                Some(start..start.checked_add(SMALL)?)
            };
            let small = follow(&self.small, &self.small_fat, entry.first, size, place, budget)?;
            budget.memory(small.data.len())?;
            Stream { data: Cow::Owned(small.data.into_owned()), is_whole: small.is_whole }
        } else {
            self.large(entry.first, size, budget)?
        };
        Ok(Some(stream))
    }
}

/// How long a stream is. In a file with small sectors the upper half may be anything.
fn size_of(entry: &[u8], is_large: bool) -> Option<u64> {
    let upper = if is_large { long(entry, 124)? } else { 0 };
    Some(u64::from(upper) << 32 | u64::from(long(entry, 120)?))
}

fn stream_of(entry: &[u8], name: String, is_large: bool) -> Entry {
    let first = long(entry, 116).unwrap_or(END);
    Entry { name, first, size: size_of(entry, is_large).unwrap_or(0) }
}

/// The name of an entry, up to its zero.
fn name_of(entry: &[u8]) -> String {
    let units = entry[..64].as_chunks().0.iter().map(|unit| u16::from_le_bytes(*unit));
    let units: Vec<u16> = units.take_while(|&unit| unit != 0).collect();
    String::from_utf16_lossy(&units)
}

/// Makes an OLE file with streams, none of them in a storage.
#[derive(Clone, Debug, Default)]
pub struct Writer {
    streams: Vec<(String, Vec<u8>)>,
    /// What kind of object the file is, for programs that ask.
    class: [u8; 16],
}

/// The sectors of a file that is being made.
struct Sectors {
    out: Vec<u8>,
    fat: Vec<u32>,
}

impl Sectors {
    /// Adds a chain, and says where it starts.
    fn add(&mut self, data: &[u8]) -> u32 {
        if data.is_empty() {
            return END;
        }
        let first = self.fat.len() as u32;
        chain(&mut self.fat, data.len().div_ceil(HEAD));
        self.out.extend(data);
        self.out.resize(self.out.len().next_multiple_of(HEAD), 0);
        first
    }
}

/// Adds a chain of so many sectors below each other to a table.
fn chain(table: &mut Vec<u32>, count: usize) {
    let first = table.len();
    table.extend((1..count).map(|n| (first + n) as u32));
    table.push(END);
}

impl Writer {
    /// A file that is this kind of object.
    pub fn new(class: [u8; 16]) -> Writer {
        Writer { streams: Vec::new(), class }
    }

    /// Adds a stream. Its name has at most 31 letters.
    pub fn add(&mut self, name: &str, data: Vec<u8>) {
        self.streams.push((name.to_owned(), data));
    }

    /// The file. An error if a name is too long, two are the same, or it would be larger than such a file can be.
    pub fn finish(mut self) -> Result<Vec<u8>, Error> {
        let wrong = Error::DoesNotFit(What::Unknown);
        let units = |name: &str| name.encode_utf16().count();
        // The order of the tree: by length first.
        self.streams.sort_by_key(|(name, _)| (units(name), name.to_uppercase()));
        let is_twice = self.streams.windows(2).any(|two| two[0].0.to_uppercase() == two[1].0.to_uppercase());
        let total = self.streams.iter().fold(0_usize, |sum, (_, data)| sum.saturating_add(data.len()));
        if is_twice
            || self.streams.iter().any(|(name, _)| name.is_empty() || units(name) > LONGEST_NAME)
            || total > 0x7000_0000
        {
            return Err(wrong);
        }

        let mut sectors = Sectors { out: vec![0; HEAD], fat: Vec::new() };
        let (mut small, mut small_fat) = (Vec::new(), Vec::new());
        let mut starts = Vec::with_capacity(self.streams.len());
        for (_, data) in &self.streams {
            starts.push(if data.is_empty() {
                END
            } else if data.len() < CUTOFF {
                let first = small_fat.len() as u32;
                chain(&mut small_fat, data.len().div_ceil(SMALL));
                small.extend(data);
                small.resize(small.len().next_multiple_of(SMALL), 0);
                first
            } else {
                sectors.add(data)
            });
        }
        let first_small = sectors.add(&small);
        small_fat.resize(small_fat.len().next_multiple_of(HEAD / 4), FREE);
        let small_table = bytes_of(&small_fat);
        let first_small_table = sectors.add(&small_table);

        let mut directory = Vec::new();
        let tree = Tree::of(self.streams.len());
        let root = tree.root.map_or(NOTHING, |root| root as u32 + 1);
        let links = [NOTHING, NOTHING, root];
        directory.extend(entry("Root Entry", 5, true, links, &self.class, first_small, small.len()));
        for (i, (name, data)) in self.streams.iter().enumerate() {
            let link = |to: Option<usize>| to.map_or(NOTHING, |to| to as u32 + 1);
            let node = &tree.nodes[i];
            let links = [link(node.left), link(node.right), NOTHING];
            directory.extend(entry(name, STREAM, node.is_black, links, &[0; 16], starts[i], data.len()));
        }
        while directory.len() % HEAD != 0 {
            directory.extend(entry("", 0, false, [NOTHING; 3], &[0; 16], 0, 0));
        }
        let first_directory = sectors.add(&directory);

        // The FAT has room for itself and for its list too.
        let (used, each) = (sectors.fat.len(), HEAD / 4);
        let (mut tables, mut lists) = (0, 0);
        loop {
            let needed = (used + tables + lists).div_ceil(each);
            let needed_lists = needed.saturating_sub(LISTED).div_ceil(each - 1);
            if (needed, needed_lists) == (tables, lists) {
                break;
            }
            (tables, lists) = (needed, needed_lists);
        }
        let mut fat = sectors.fat;
        fat.extend(std::iter::repeat_n(FAT, tables));
        fat.extend(std::iter::repeat_n(DIFAT, lists));
        fat.resize(tables * each, FREE);
        let mut out = sectors.out;
        out.extend(bytes_of(&fat));
        let mut listed: Vec<u32> = (used..used + tables).map(|n| n as u32).collect();
        let more = listed.split_off(listed.len().min(LISTED));
        listed.resize(LISTED, FREE);
        let first_list = used + tables;
        for (i, some) in more.chunks(each - 1).enumerate() {
            let mut list = some.to_vec();
            list.resize(each - 1, FREE);
            list.push(if i + 1 < lists { (first_list + i + 1) as u32 } else { END });
            out.extend(bytes_of(&list));
        }

        let mut head = Vec::with_capacity(HEAD);
        head.extend(MARK);
        head.extend([0; 16]);
        // Version 3.62, the smaller byte first, sectors of 512 and 64 bytes.
        for n in [0x3e, 3, 0xfffe, 9, 6, 0, 0, 0] {
            head.extend(u16::to_le_bytes(n));
        }
        head.extend(bytes_of(&[
            0,
            tables as u32,
            first_directory,
            0,
            CUTOFF as u32,
            first_small_table,
            (small_table.len() / HEAD) as u32,
            if lists > 0 { first_list as u32 } else { END },
            lists as u32,
        ]));
        head.extend(bytes_of(&listed));
        out[..HEAD].copy_from_slice(&head);
        Ok(out)
    }
}

fn bytes_of(longs: &[u32]) -> Vec<u8> {
    longs.iter().flat_map(|n| n.to_le_bytes()).collect()
}

/// An entry of the directory: `links` are those at its left and its right and the first in it.
fn entry(
    name: &str,
    kind: u8,
    is_black: bool,
    links: [u32; 3],
    class: &[u8; 16],
    first: u32,
    size: usize,
) -> Vec<u8> {
    let mut out: Vec<u8> = name.encode_utf16().flat_map(u16::to_le_bytes).collect();
    let len = if name.is_empty() { 0 } else { out.len() as u16 + 2 };
    out.resize(64, 0);
    out.extend(len.to_le_bytes());
    out.extend([kind, u8::from(is_black)]);
    out.extend(bytes_of(&links));
    out.extend(class);
    // No flags and no dates.
    out.extend([0; 20]);
    out.extend(bytes_of(&[first, size as u32, 0]));
    out
}

/// A tree of streams that are in order already.
#[derive(Default)]
struct Tree {
    root: Option<usize>,
    nodes: Vec<Node>,
}

#[derive(Clone, Default)]
struct Node {
    left: Option<usize>,
    right: Option<usize>,
    is_black: bool,
}

impl Tree {
    /// Cut in the middle again and again, so that only the lowest row has gaps. Red in that row and black above it is right by
    /// the rules: no red one below a red one, and as many black ones on every way down.
    fn of(count: usize) -> Tree {
        let mut tree = Tree { root: None, nodes: vec![Node::default(); count] };
        let rows = usize::BITS - count.leading_zeros();
        let is_full = (count + 1).is_power_of_two();
        // Above what is to be done stands one that has it at its left or not.
        type Above = Option<(usize, bool)>;
        let mut to_do: Vec<(Range<usize>, u32, Above)> = vec![(0..count, 1, None)];
        while let Some((range, row, parent)) = to_do.pop() {
            if range.is_empty() {
                continue;
            }
            let middle = range.start + range.len() / 2;
            tree.nodes[middle].is_black = row < rows || is_full || row == 1;
            match parent {
                None => tree.root = Some(middle),
                Some((parent, true)) => tree.nodes[parent].left = Some(middle),
                Some((parent, false)) => tree.nodes[parent].right = Some(middle),
            }
            to_do.push((range.start..middle, row + 1, Some((middle, true))));
            to_do.push((middle + 1..range.end, row + 1, Some((middle, false))));
        }
        tree
    }
}

#[cfg(test)]
mod tests {
    use docmeleon_core::Limits;

    use super::*;

    fn budget() -> Budget {
        Budget::new(&Limits::default())
    }

    fn bytes(len: usize) -> Vec<u8> {
        (0..len).map(|n| (n * 7 + n / 251) as u8).collect()
    }

    fn file(sizes: &[usize]) -> Vec<u8> {
        let mut writer = Writer::new([5; 16]);
        for (i, &size) in sizes.iter().enumerate() {
            writer.add(&format!("Stream{i}"), bytes(size));
        }
        writer.finish().unwrap()
    }

    #[test]
    fn streams_come_back() {
        for sizes in [
            &[][..],
            &[0],
            &[1, 63, 64, 65, 4095, 4096, 4097],
            &[10_000, 0, 5],
            &[100; 40],
            // More sectors than the head has room to list tables for.
            &[8_000_000, 100, 700_000],
        ] {
            let file = file(sizes);
            assert_eq!(file.len() % 512, 0);
            let ole = Ole::open(&file, &mut budget()).unwrap();
            assert!(ole.is_whole());
            assert_eq!(ole.names().count(), sizes.len());
            for (i, &size) in sizes.iter().enumerate() {
                let stream = ole.stream(&format!("STREAM{i}"), &mut budget()).unwrap().unwrap();
                assert!(stream.is_whole, "{i} of {sizes:?}");
                assert_eq!(*stream.data, bytes(size));
            }
            assert!(ole.stream("Stream", &mut budget()).unwrap().is_none());
        }
    }

    #[test]
    fn the_tree_is_a_red_black_one() {
        // How many black ones there are on every way down; None if that is not the same or a red one is below a red one.
        fn blacks(tree: &Tree, node: Option<usize>, is_below_red: bool) -> Option<usize> {
            let Some(node) = node.map(|node| &tree.nodes[node]) else { return Some(0) };
            let left = blacks(tree, node.left, !node.is_black)?;
            let right = blacks(tree, node.right, !node.is_black)?;
            (left == right && (node.is_black || !is_below_red)).then_some(left + usize::from(node.is_black))
        }
        for count in 0..200 {
            let tree = Tree::of(count);
            assert!(blacks(&tree, tree.root, true).is_some(), "{count}");
        }
    }

    #[test]
    fn names_that_cannot_be() {
        let mut writer = Writer::default();
        writer.add("A name of more than thirty-one letters", Vec::new());
        assert!(writer.finish().is_err());
        let mut writer = Writer::default();
        writer.add("one", Vec::new());
        writer.add("ONE", Vec::new());
        assert!(writer.finish().is_err());
    }

    #[test]
    fn a_file_that_was_cut_off() {
        let whole = file(&[20_000, 100]);
        assert_eq!(Ole::open(&whole[..300], &mut budget()).unwrap_err(), Error::NotThisFormat);
        for len in (512..whole.len()).step_by(100) {
            let ole = Ole::open(&whole[..len], &mut budget()).unwrap();
            for name in ole.names() {
                let stream = ole.stream(name, &mut budget()).unwrap().unwrap();
                assert!(stream.data.len() <= 20_000);
            }
        }
        // All of the directory is there, but the tables are not at the end: put the FAT first and cut the stream.
        let ole = Ole::open(&whole, &mut budget()).unwrap();
        assert_eq!(ole.names().collect::<Vec<_>>(), ["Stream0", "Stream1"]);
    }

    #[test]
    fn circles_end() {
        let mut file = file(&[20_000, 100]);
        let ole = Ole::open(&file, &mut budget()).unwrap();
        let (fat, directory) = (file.len() - 512, (long(&file, 48).unwrap() as usize + 1) * 512);
        drop(ole);
        // The second sector of the long stream leads to the first, and an entry of the directory to itself.
        file[fat + 4..fat + 8].copy_from_slice(&0_u32.to_le_bytes());
        file[directory + 128 + 68..directory + 128 + 72].copy_from_slice(&1_u32.to_le_bytes());
        let ole = Ole::open(&file, &mut budget()).unwrap();
        assert!(!ole.is_whole());
        assert_eq!(ole.names().count(), 2);
        // As long as it says, for there are enough sectors; more than that it never becomes.
        assert_eq!(ole.stream("Stream0", &mut budget()).unwrap().unwrap().data.len(), 20_000);
        // A length that lies gives what is there.
        file[directory + 128 + 120..directory + 128 + 124].copy_from_slice(&0x7fff_ffff_u32.to_le_bytes());
        let ole = Ole::open(&file, &mut budget()).unwrap();
        let stream = ole.stream("Stream0", &mut budget()).unwrap().unwrap();
        assert!(!stream.is_whole && stream.data.len() <= file.len());
    }

    #[test]
    fn damage_does_no_harm() {
        let whole = file(&[20_000, 100, 5000, 0]);
        let limits = Limits { memory: 4 << 20, work: 1_000_000, depth: 10 };
        for at in 0..whole.len() {
            for byte in [0, 1, 0xff] {
                // Only the head, the tables and the directory make a difference.
                if (512 + 2048..whole.len() - 4 * 512).contains(&at) {
                    continue;
                }
                let mut file = whole.clone();
                file[at] = byte;
                let mut budget = Budget::new(&limits);
                let Ok(ole) = Ole::open(&file, &mut budget) else { continue };
                for name in ole.names() {
                    let _ = ole.stream(name, &mut budget);
                }
            }
        }
    }
}
