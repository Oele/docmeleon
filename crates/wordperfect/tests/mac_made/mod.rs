//! Makes files of WordPerfect for the Macintosh, byte by byte.

#![allow(dead_code, unreachable_pub, reason = "a module of tests, of which each uses some")]

/// A file with only a text.
pub fn file(text: &[u8]) -> Vec<u8> {
    file_with(&[], text)
}

/// A file with resources, those of a kind next to each other: the kind, the number, and what is in it.
pub fn file_with(resources: &[(&[u8; 4], u16, &[u8])], text: &[u8]) -> Vec<u8> {
    let fork = if resources.is_empty() { Vec::new() } else { fork(resources) };
    let start = (16 + fork.len()) as u32;
    [&b"\xffWPC"[..], &start.to_le_bytes(), &[1, 0x2c, 3, 0, 0, 0, 0, 0], &fork, text].concat()
}

fn fork(resources: &[(&[u8; 4], u16, &[u8])]) -> Vec<u8> {
    let mut data = Vec::new();
    // The kinds, and of each kind its entries.
    let mut kinds: Vec<(&[u8; 4], Vec<u8>)> = Vec::new();
    for &(kind, number, bytes) in resources {
        if kinds.last().is_none_or(|last| last.0 != kind) {
            kinds.push((kind, Vec::new()));
        }
        let entry =
            [&number.to_be_bytes()[..], &[0xff; 2], &(data.len() as u32).to_be_bytes(), &[0; 4]].concat();
        kinds.last_mut().expect("a kind").1.extend(entry);
        data.extend((bytes.len() as u32).to_be_bytes());
        data.extend(bytes);
    }
    let mut list = ((kinds.len() - 1) as u16).to_be_bytes().to_vec();
    let mut at = 2 + 8 * kinds.len();
    for (kind, entries) in &kinds {
        list.extend(*kind);
        list.extend(((entries.len() / 12 - 1) as u16).to_be_bytes());
        list.extend((at as u16).to_be_bytes());
        at += entries.len();
    }
    list.extend(kinds.iter().flat_map(|(_, entries)| entries));
    let map = [&[0; 24][..], &[0, 28], &[0; 2], &list].concat();
    let places = [16, 16 + data.len(), data.len(), map.len()].map(|n| (n as u32).to_be_bytes());
    [places.concat(), data, map].concat()
}

/// Points as the file has them.
pub fn longs(points: &[i32]) -> Vec<u8> {
    points.iter().flat_map(|&n| (n << 16).to_be_bytes()).collect()
}

pub fn group(code: u8, which: u8, data: &[u8]) -> Vec<u8> {
    let len = (data.len() as u16 + 4).to_be_bytes();
    [&[code, which][..], &len, data, &len, &[which, code]].concat()
}

/// An attribute starts, or ends.
pub fn on(attribute: u8) -> Vec<u8> {
    vec![0xc3, attribute, 1, 0xc3]
}

pub fn off(attribute: u8) -> Vec<u8> {
    vec![0xc3, attribute, 0x80, 0xc3]
}

/// A character by its number for the Macintosh and those of WordPerfect.
pub fn sign(mac: u8, set: u8, number: u8) -> Vec<u8> {
    vec![0xc0, mac, set, number, 0xc0]
}

pub fn font(number: u8, name: &str) -> Vec<u8> {
    group(0xd1, 1, &[&[0; 8][..], &[0, number, 0, 0, name.len() as u8], name.as_bytes()].concat())
}

pub fn size(points: u8) -> Vec<u8> {
    group(0xd1, 2, &[0, 12, 0, points])
}

pub fn color(color: [u16; 3]) -> Vec<u8> {
    group(0xd1, 0, &[&[0; 6][..], &color.map(u16::to_be_bytes).concat()].concat())
}

/// The end of a line of this kind.
pub fn end(which: u8) -> Vec<u8> {
    group(0xdc, which, b"")
}

/// The start or the end of a change.
pub fn change(kind: u8, number: u8) -> Vec<u8> {
    vec![0xcd, kind, 0, 0, 0, 0, 0, number, 0xcd]
}

pub fn tab(flags: u8, points: i32) -> Vec<u8> {
    tab2(0, flags, points)
}

/// A tab, or what else moves the text on in its line.
pub fn tab2(kind: u8, flags: u8, points: i32) -> Vec<u8> {
    [&[0xc1, kind, flags][..], &longs(&[points]), &[0xc1]].concat()
}

pub fn indent(kind: u8, points: i32) -> Vec<u8> {
    [&[0xc2, kind][..], &longs(&[points]), &[0xc2]].concat()
}

/// The start of a table with columns so wide, and thin lines everywhere.
pub fn table(place: u8, columns: &[i32]) -> Vec<u8> {
    let mut head = vec![0; 96];
    head[8..12].fill(1);
    head[36..40].fill(1);
    head[64..70].copy_from_slice(&[0xff, 0xff, 0xff, 0xff, 0xff, 0xfe]);
    head[71] = place;
    head[95] = columns.len() as u8;
    let columns = columns.iter().flat_map(|&wide| [vec![0; 2], longs(&[wide]), vec![0; 4]].concat());
    head.extend(columns);
    group(0xe2, 1, &head)
}

/// A box with the resource of this number, or with a content of its own. In this place: 0 with the paragraph, 1 on the page, 2 as a letter.
pub fn a_box(which: u8, place: u8, number: u8, size: [i32; 2], caption: &[u8], content: &[u8]) -> Vec<u8> {
    let mut head = [0; 78];
    head[14] = place;
    head[20..28].copy_from_slice(&longs(&size));
    head[51] = number;
    head[60..68].copy_from_slice(&longs(&size));
    let len = (caption.len() as u16).to_be_bytes();
    group(0xda, which, &[&head[..], &len, caption, content].concat())
}
