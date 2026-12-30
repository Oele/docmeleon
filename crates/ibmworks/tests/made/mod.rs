//! Files of IBM Works for OS/2, made here.

#![allow(dead_code, reason = "not every test needs all of it")]

pub(crate) const BODY: i16 = -3;
pub(crate) const HEADER: i16 = -6;
pub(crate) const FOOTER: i16 = -7;
/// Where the records begin.
pub(crate) const RECORDS: usize = 0x20a;

/// The numbers in the head of a paragraph: which margins it has, the right one, the first line, the left one, the number of its tab
/// stops, its alignment and the room between its lines.
pub(crate) const USUAL: [i16; 7] = [-1, -1, 0, 0, 0, 0, 0];

pub(crate) fn paragraph(kind: i16, head: [i16; 7], text: &[u8]) -> Vec<u8> {
    let mut data = kind.to_le_bytes().to_vec();
    data.extend(head.iter().flat_map(|number| number.to_le_bytes()));
    data.extend((text.len() as u16).to_le_bytes());
    data.extend(text);
    data
}

/// The tab stops behind a paragraph: kinds and places.
pub(crate) fn stops(stops: &[(u16, i16)]) -> Vec<u8> {
    let mut data = vec![0, 0];
    data.extend((stops.len() as u16).to_le_bytes());
    for (kind, place) in stops {
        data.extend(kind.to_le_bytes());
        data.extend(place.to_le_bytes());
    }
    data.resize(84, 0);
    data
}

/// Something on a page, or in the paragraph before it.
pub(crate) fn object(kind: u16, is_in_text: bool, page: u16, edges: [i32; 4], more: &[u8]) -> Vec<u8> {
    let mut data = vec![0; 276];
    data[..2].copy_from_slice(&(-2_i16).to_le_bytes());
    data[4] = if is_in_text { 3 } else { 0 };
    data[6..8].copy_from_slice(&page.to_le_bytes());
    data[10..12].copy_from_slice(&kind.to_le_bytes());
    data[36..52].copy_from_slice(&numbers(&edges));
    data.extend(more);
    data
}

/// Bytes with their length before them.
pub(crate) fn sized(bytes: &[u8]) -> Vec<u8> {
    [&(bytes.len() as u32).to_le_bytes(), bytes].concat()
}

pub(crate) fn numbers(numbers: &[i32]) -> Vec<u8> {
    numbers.iter().flat_map(|number| number.to_le_bytes()).collect()
}

/// A bitmap of one dot, as a file.
pub(crate) fn bitmap() -> Vec<u8> {
    let mut data = b"BM".to_vec();
    data.extend(numbers(&[14 + 40 + 4, 0, 14 + 40, 40, 1, 1, 0x18_0001, 0, 4, 0, 0, 0, 0]));
    data.extend([1, 2, 3, 0]);
    data
}

/// A table on a page, with this font in all its cells.
pub(crate) fn table(
    page: u16,
    edges: [i32; 4],
    columns: &[i32],
    rows: &[(i32, &[&[u8]])],
    font: i32,
) -> Vec<u8> {
    let mut data = vec![0; 334];
    data[..2].copy_from_slice(&(-5_i16).to_le_bytes());
    data[34..50].copy_from_slice(&numbers(&edges));
    data[244..246].copy_from_slice(&page.to_le_bytes());
    data[310..318].copy_from_slice(&numbers(&[rows.len() as i32, columns.len() as i32]));
    columns.iter().for_each(|&width| data.extend(numbers(&[0, width])));
    rows.iter().for_each(|&(height, _)| data.extend(numbers(&[0, height, 0])));
    for (_, cells) in rows {
        for cell in *cells {
            data.extend(numbers(&[font, 0x141, 72, 72, 72, 0, 0, 0, 0, 0, 256, cell.len() as i32]));
        }
        cells.iter().for_each(|cell| data.extend(*cell));
    }
    let len = data.len() as i32 - 6;
    data[2..6].copy_from_slice(&len.to_le_bytes());
    data
}

/// A font of the list at the end.
pub(crate) fn font(number: u16, name: &str, size: u16, look: u16) -> Vec<u8> {
    let mut data = number.to_le_bytes().to_vec();
    data.push(0);
    data.extend(name.as_bytes());
    data.resize(40, 0);
    data.extend(size.to_le_bytes());
    data.extend(look.to_le_bytes());
    data.extend([0; 2]);
    data
}

/// Fonts for all tests: the usual one, a bold one, one with a line under it, and one with signs.
pub(crate) fn fonts() -> Vec<Vec<u8>> {
    vec![
        font(3, "Helvetica Bold", 14, 0),
        font(4, "Times New Roman Italic", 12, 0x10),
        font(5, "ZapfDingbats", 10, 0x0400),
        font(1, "Helvetica", 10, 0x0400),
    ]
}

/// A file with these records, of so many pages.
pub(crate) fn file(records: &[Vec<u8>], fonts: &[Vec<u8>], pages: u16) -> Vec<u8> {
    let mut data = vec![0; RECORDS];
    data[..18].copy_from_slice(b"IBM Works OS/2\0\0WP");
    data[0x30..0x37].copy_from_slice(b"A title");
    let paper = [12240, 15840, 1800, 1440, 1440, 720];
    data[0x172..0x18a].copy_from_slice(&numbers(&paper));
    data[0x208..0x20a].copy_from_slice(&pages.to_le_bytes());
    data.extend(records.concat());
    data.extend((-4_i16).to_le_bytes());
    let place = data.len() as i32;
    data[0x1a8..0x1ac].copy_from_slice(&place.to_le_bytes());
    data.extend((fonts.len() as u16).to_le_bytes());
    data.extend(fonts.concat());
    data.extend([0xf8, 0xff, 1, 0, 0xff, 0xff]);
    data
}
