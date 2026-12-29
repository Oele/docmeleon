//! OLE files with streams in storages, which the library itself does not write.

use docmeleon_packing::ole::Writer;

use super::little::{longs, words};

const SECTOR: usize = 512;
const END: u32 = 0xffff_fffe;
const NONE: u32 = 0xffff_ffff;

/// An entry of the list: its name, its kind, what is in it, where its stream starts and how long that is.
struct Entry {
    name: String,
    kind: u8,
    children: Vec<usize>,
    start: u32,
    len: u32,
}

/// Where a storage is in the list; it comes in if it is not there.
fn storage(entries: &mut Vec<Entry>, within: usize, name: &str) -> usize {
    let found = entries[within].children.iter().copied().find(|&child| entries[child].name == name);
    found.unwrap_or_else(|| add(entries, within, name, 1, 0, 0))
}

fn add(entries: &mut Vec<Entry>, within: usize, name: &str, kind: u8, start: u32, len: u32) -> usize {
    entries.push(Entry { name: name.to_owned(), kind, children: Vec::new(), start, len });
    let number = entries.len() - 1;
    entries[within].children.push(number);
    number
}

/// A file with these streams, the storages in whose names end with a slash.
pub(crate) fn ole(streams: &[(&str, Vec<u8>)]) -> Vec<u8> {
    if streams.iter().all(|stream| !stream.0.contains('/')) {
        let mut out = Writer::new([0; 16]);
        for (name, data) in streams {
            out.add(name, data.clone());
        }
        return out.finish().unwrap();
    }
    let root = Entry { name: "Root Entry".to_owned(), kind: 5, children: Vec::new(), start: END, len: 0 };
    let (mut entries, mut table, mut body) = (vec![root], Vec::new(), Vec::new());
    let mut put = |data: &[u8]| {
        let start = table.len() as u32;
        let count = data.len().div_ceil(SECTOR) as u32;
        table.extend((1..=count).map(|n| if n == count { END } else { start + n }));
        body.extend(data);
        body.resize(body.len().next_multiple_of(SECTOR), 0);
        if count == 0 { END } else { start }
    };
    for (path, data) in streams {
        let mut names: Vec<&str> = path.split('/').collect();
        let name = names.pop().unwrap();
        let within = names.iter().fold(0, |within, name| storage(&mut entries, within, name));
        add(&mut entries, within, name, 2, put(data), data.len() as u32);
    }
    let mut list = Vec::new();
    // What is in one storage hangs in a tree that is a chain here: each has the next at its right.
    let mut right = vec![NONE; entries.len()];
    for entry in &entries {
        let mut children = entry.children.clone();
        children.sort_by_key(|&child| (entries[child].name.len(), entries[child].name.to_uppercase()));
        children.windows(2).for_each(|pair| right[pair[0]] = pair[1] as u32);
    }
    for (number, entry) in entries.iter().enumerate() {
        let mut name = words(&entry.name.encode_utf16().chain([0]).collect::<Vec<u16>>());
        let len = name.len() as u16;
        name.resize(64, 0);
        list.extend(name);
        list.extend(words(&[len, u16::from_le_bytes([entry.kind, 1])]));
        let first = |&child: &usize| (entries[child].name.len(), entries[child].name.to_uppercase());
        let child = entry.children.iter().copied().min_by_key(first).map_or(NONE, |child| child as u32);
        list.extend(longs(&[NONE, right[number], child]));
        list.extend([0; 36]);
        list.extend(longs(&[entry.start, entry.len, 0]));
    }
    list.resize(list.len().next_multiple_of(SECTOR), 0);
    let directory = put(&list);
    let own = table.len() as u32;
    assert!(table.len() < SECTOR / 4, "one sector is enough for the table");
    table.push(0xffff_fffd);
    table.resize(SECTOR / 4, NONE);
    let mut out = b"\xd0\xcf\x11\xe0\xa1\xb1\x1a\xe1".to_vec();
    out.extend([0; 16]);
    out.extend(words(&[0x3e, 3, 0xfffe, 9, 6, 0, 0, 0]));
    // No stream is short enough to be among the small ones.
    out.extend(longs(&[0, 1, directory, 0, 0, END, 0, END, 0, own]));
    out.resize(SECTOR, 0xff);
    out.extend(body);
    out.extend(longs(&table));
    out
}
