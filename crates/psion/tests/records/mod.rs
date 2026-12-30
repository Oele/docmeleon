//! Files of the Series 3, made of their records.
#![allow(dead_code, reason = "not every test needs all of them")]

pub(crate) fn words(words: &[u16]) -> Vec<u8> {
    words.iter().flat_map(|word| word.to_le_bytes()).collect()
}

pub(crate) fn record(kind: u16, data: &[u8]) -> Vec<u8> {
    [&words(&[kind, data.len() as u16])[..], data].concat()
}

/// Records with the head of a file before them.
pub(crate) fn file(records: &[Vec<u8>]) -> Vec<u8> {
    let mut out = b"PSIONWPDATAFILE\0\x01\0\0\0".to_vec();
    out.extend([0xea; 18]);
    out.extend([0; 2]);
    out.extend(records.concat());
    out
}

/// What a style says of letters: its font, its bits, its size and the bits that it leaves to another one.
pub(crate) type Face = (u16, u8, u16, u8);

pub(crate) const TIMES: Face = (24, 0, 240, 0);

fn face(code: &[u8; 2], name: &str, kind: u8, (font, bits, size, inherited): Face) -> Vec<u8> {
    let mut out = [&code[..], name.as_bytes()].concat();
    out.resize(18, 0);
    out.extend([kind, 0]);
    out.extend([&words(&[font])[..], &[bits, 0], &words(&[size]), &[inherited, 0]].concat());
    out
}

/// How paragraphs stand: left, right, first line, alignment, line, above, below, bits, level, and tab stops with their kinds.
#[derive(Clone, Copy, Default)]
pub(crate) struct Stand<'a> {
    pub(crate) edges: [i16; 3],
    pub(crate) alignment: u16,
    pub(crate) rooms: [u16; 3],
    pub(crate) bits: u16,
    pub(crate) level: u16,
    pub(crate) tabs: &'a [[u16; 2]],
}

pub(crate) fn style(code: &[u8; 2], name: &str, kind: u8, look: Face, stand: Stand<'_>) -> Vec<u8> {
    let mut out = face(code, name, kind, look);
    out.extend(stand.edges.iter().flat_map(|edge| edge.to_le_bytes()));
    out.extend(words(&[stand.alignment]));
    out.extend(words(&stand.rooms));
    out.extend(words(&[stand.bits, stand.level, stand.tabs.len() as u16]));
    out.extend(stand.tabs.iter().flat_map(|stop| words(stop)));
    out.resize(80, 0);
    record(6, &out)
}

pub(crate) fn emphasis(code: &[u8; 2], name: &str, kind: u8, look: Face) -> Vec<u8> {
    record(7, &face(code, name, kind | 1, look))
}

/// The record of the pages: the paper, the margins with the size of the text, whether it lies on its side, how the header and the
/// footer look (font, bits, size, alignment and whether they are on the first page), the first number less one, how many pages
/// there are, how numbers
/// look, and whether single lines may be alone.
pub(crate) fn pages(
    sizes: [u16; 8],
    on_side: u16,
    bands: [[u8; 8]; 2],
    numbers: [u16; 3],
    widows: u8,
) -> Vec<u8> {
    let mut out = words(&sizes);
    out.extend(words(&[on_side, 0, 1, 0xffff]));
    out.extend(bands.concat());
    out.extend(words(&[numbers[0], numbers[1], numbers[2], 0, 0, 240]));
    out.extend([0, widows, 0, 0, 0, 0]);
    record(2, &out)
}

pub(crate) const A4: [u16; 8] = [11906, 16838, 1800, 1700, 8306, 13238, 720, 700];
pub(crate) const BAND: [u8; 8] = [24, 0, 0, 0, 240, 0, 0, 1];

pub(crate) fn run(len: u16, style: &[u8; 2], emphasis: &[u8; 2]) -> Vec<u8> {
    [&words(&[len])[..], style, emphasis].concat()
}

/// The usual styles, a text and its runs.
pub(crate) fn plain(text: &[u8], runs: &[Vec<u8>]) -> Vec<Vec<u8>> {
    vec![
        record(1, &[0; 10]),
        pages(A4, 0, [BAND; 2], [0; 3], 0),
        record(3, b"\0ROM::GENERAL.WDR\0"),
        record(4, b"\0"),
        record(5, b"\0"),
        style(b"BT", "Body text", 6, TIMES, Stand { level: 9, ..Stand::default() }),
        emphasis(b"NN", "Normal", 6, (0xffff, 0, 0, 31)),
        emphasis(b"BB", "Bold", 0, (0xffff, 2, 0, 29)),
        record(8, text),
        record(9, &runs.concat()),
    ]
}
