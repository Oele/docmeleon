//! OLE files, as far as it takes to get one stream out of them.

use std::borrow::Cow;

/// How such a file starts.
pub(super) const MARK: [u8; 8] = [0xd0, 0xcf, 0x11, 0xe0, 0xa1, 0xb1, 0x1a, 0xe1];

/// How long the start is, and a line of the directory.
const HEAD: usize = 512;
const LINE: usize = 128;
/// The numbers from here on are no sectors.
const NONE: u32 = 0xffff_fffa;
/// How many sectors of the table the start names.
const FIRST: usize = 109;

fn word(data: &[u8], at: usize) -> Option<u16> {
    data.get(at..at + 2).map(|b| u16::from_le_bytes([b[0], b[1]]))
}

fn long(data: &[u8], at: usize) -> Option<u32> {
    data.get(at..at + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
}

/// The stream with this name, in whatever folder.
pub(super) fn stream<'a>(data: &'a [u8], name: &str) -> Option<Cow<'a, [u8]>> {
    let size = 1usize.checked_shl(word(data, 30)?.into()).filter(|size| matches!(size, 512 | 4096))?;
    let small = 1usize.checked_shl(word(data, 32)?.into()).filter(|size| (8..=512).contains(size))?;
    let sector = |number: u32| -> &'a [u8] {
        let start = HEAD.max(size) + number as usize * size;
        let rest = data.get(start..).unwrap_or_default();
        &rest[..size.min(rest.len())]
    };

    // Where the table is that says which sector comes after which.
    let mut places: Vec<u32> = (0..FIRST).filter_map(|i| long(data, 76 + 4 * i)).collect();
    let mut more = long(data, 68)?;
    while more < NONE && places.len() < data.len() / size + FIRST {
        let next = sector(more);
        let (numbers, last) = next.split_at_checked(size - 4)?;
        places.extend(numbers.as_chunks::<4>().0.iter().map(|&b| u32::from_le_bytes(b)));
        more = long(last, 0)?;
    }
    let mut table = Vec::new();
    for place in places.into_iter().filter(|&place| place < NONE).take(data.len() / size + 1) {
        table.extend(sector(place).as_chunks::<4>().0.iter().map(|&b| u32::from_le_bytes(b)));
    }
    let most = data.len() / size + 1;
    let read = |start: u32| chain(&table, start, most).flat_map(sector).copied().collect::<Vec<u8>>();

    let directory = read(long(data, 48)?);
    let name: Vec<u8> = name.encode_utf16().chain([0]).flat_map(u16::to_le_bytes).collect();
    // The first line is the root, which has the short streams.
    let root = long(&directory, 116)?;
    let line =
        directory.as_chunks::<LINE>().0.iter().find(|line| line[66] == 2 && line.starts_with(&name))?;
    let (start, len) = (long(line, 116)?, long(line, 120)? as usize);
    let mut stream = if len >= long(data, 56)? as usize {
        read(start)
    } else {
        let shorts = read(root);
        let table = read(long(data, 60)?);
        let table: Vec<u32> = table.as_chunks::<4>().0.iter().map(|&b| u32::from_le_bytes(b)).collect();
        let part = |number: u32| shorts.chunks(small).nth(number as usize).unwrap_or_default();
        chain(&table, start, shorts.len() / small + 1).flat_map(part).copied().collect()
    };
    stream.truncate(len);
    Some(Cow::Owned(stream))
}

/// The sectors that belong to each other from this one on, and no more than there are.
fn chain(table: &[u32], start: u32, most: usize) -> impl Iterator<Item = u32> {
    let next = |&number: &u32| table.get(number as usize).copied().filter(|&next| next < NONE);
    std::iter::successors(Some(start).filter(|&start| start < NONE), next).take(most)
}

#[cfg(test)]
mod tests {
    use super::*;

    const LAST: u32 = 0xffff_fffe;

    /// An OLE file with one stream. The table is in the first sector, the directory in the second, the table of the short parts in
    /// the third, and after them comes the stream. If it is short, that is what the root has.
    fn file(name: &str, content: &[u8]) -> Vec<u8> {
        let is_short = content.len() < 4096;
        let count = content.len().div_ceil(512) as u32;
        let chain = |count: u32, from: u32| (1..count).map(move |i| from + i).chain([LAST]);
        let sector = |numbers: &mut dyn Iterator<Item = u32>| {
            let mut bytes: Vec<u8> = numbers.flat_map(u32::to_le_bytes).collect();
            bytes.resize(512, 0xff);
            bytes
        };
        let mut head = vec![0; 512];
        let mut put = |at: usize, bytes: &[u8]| head[at..at + bytes.len()].copy_from_slice(bytes);
        put(0, &MARK);
        put(30, &[9, 0, 6, 0]);
        put(48, &1u32.to_le_bytes());
        put(56, &4096u32.to_le_bytes());
        put(60, &2u32.to_le_bytes());
        put(68, &LAST.to_le_bytes());
        put(76, &[0xff; 436]);
        put(76, &0u32.to_le_bytes());
        let line = |name: &str, kind: u8, start: u32, len: usize| {
            let mut line: Vec<u8> = name.encode_utf16().flat_map(u16::to_le_bytes).collect();
            line.resize(LINE, 0);
            line[66] = kind;
            line[116..120].copy_from_slice(&start.to_le_bytes());
            line[120..124].copy_from_slice(&(len as u32).to_le_bytes());
            line
        };
        let start = if is_short { 0 } else { 3 };
        let mut directory = line("Root Entry", 5, 3, content.len());
        directory.extend(line("Other", 2, 0, 4));
        directory.extend(line(name, 2, start, content.len()));
        directory.resize(512, 0);
        let table = sector(&mut [LAST - 1, LAST, LAST].into_iter().chain(chain(count, 3)));
        let shorts = sector(&mut chain(content.len().div_ceil(64) as u32, 0));
        [&head, &table, &directory, &shorts, content].concat()
    }

    #[test]
    fn one_stream_out_of_a_file() {
        for len in [1, 64, 700, 4095, 4096, 5000] {
            let content: Vec<u8> = (0..len).map(|i: u32| (i % 251) as u8).collect();
            let file = file("Main", &content);
            assert_eq!(stream(&file, "Main").as_deref(), Some(&content[..]), "{len}");
            assert_eq!(stream(&file, "Mai"), None);
            // What is damaged gives less or nothing.
            for at in 0..file.len().min(2048) {
                let mut file = file.clone();
                file[at] ^= 0xff;
                assert!(stream(&file, "Main").is_none_or(|got| got.len() <= content.len().max(file.len())));
                stream(&file[..at], "Main");
            }
        }
    }
}
