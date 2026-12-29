//! Files of Works 5 and later for Windows.

use super::little::{longs, words};
use super::pc::metafile;
use super::storage::ole;

/// A value.
#[derive(Clone, Copy)]
pub(crate) enum V<'a> {
    Yes,
    No,
    Byte(u8),
    Long(i32),
    Part(&'a [u8; 4], u32),
    Bytes(&'a [u8]),
    Block(Values<'a>),
}

use V::{Block, Byte, Bytes, Long, No, Part, Yes};

/// Values with their numbers.
pub(crate) type Values<'a> = &'a [(u8, V<'a>)];

/// A paragraph: how it stands, and its text in pieces, each with its look.
pub(crate) type Para<'a> = (Values<'a>, &'a [(&'a str, Values<'a>)]);

/// Values as a file has them.
pub(crate) fn block(values: Values<'_>) -> Vec<u8> {
    let mut out = vec![0; 4];
    for &(number, value) in values {
        out.push(number);
        match value {
            Yes => out.push(0x0a),
            No => out.push(0x02),
            Byte(n) => out.extend([0x12, n, 0xcc]),
            Long(n) => {
                out.push(0x22);
                out.extend(n.to_le_bytes());
            }
            Part(name, number) => {
                out.push(0x2a);
                out.extend(name);
                out.extend(longs(&[number]));
            }
            Bytes(bytes) => {
                out.push(0x8a);
                out.extend(longs(&[bytes.len() as u32 + 4]));
                out.extend(bytes);
            }
            Block(values) => {
                out.push(0x82);
                out.extend(block(values));
            }
        }
    }
    let len = out.len() as u32;
    out[..4].copy_from_slice(&longs(&[len]));
    out
}

/// A list of blocks with a place for each, and one for the end.
pub(crate) fn places(at: &[u32], blocks: &[Values<'_>]) -> Vec<u8> {
    let mut out = longs(&[blocks.len() as u32, 8, 0xff]);
    out.extend(longs(at));
    out.extend(blocks.iter().flat_map(|values| block(values)));
    out
}

/// The looks of the cells of tables, each with its number.
pub(crate) fn tables(all: &[(u32, &[Values<'_>])]) -> Vec<u8> {
    let mut out = longs(&[0, all.len() as u32]);
    out.extend(all.iter().flat_map(|table| longs(&[table.0])));
    for (_, cells) in all {
        out.extend(block(&[]));
        out.extend(longs(&[cells.len() as u32]));
        out.extend(cells.iter().flat_map(|cell| block(cell)));
    }
    out
}

/// Things that say themselves where each of them starts.
fn items(all: &[Vec<u8>]) -> Vec<u8> {
    let len: usize = all.iter().map(|item| item.len() + 4).sum();
    let mut out = longs(&[len as u32, all.len() as u32, 0, 0, 0]);
    let mut at = 4 * all.len();
    for item in all {
        out.extend(longs(&[at as u32]));
        at += item.len();
    }
    out.extend(all.concat());
    out
}

fn name(name: &str, after: &[u8]) -> Vec<u8> {
    let name: Vec<u16> = name.encode_utf16().collect();
    [words(&[name.len() as u16]), words(&name), after.to_vec()].concat()
}

/// What a file has besides its text.
#[derive(Clone, Copy)]
pub(crate) struct Extra<'a> {
    /// Each with its family.
    pub fonts: &'a [(&'a str, u8)],
    /// Each with its number, and how its letters and its paragraphs look.
    pub styles: &'a [(&'a str, i32, Values<'a>, Values<'a>)],
    /// The kinds of the texts, and how many of the paragraphs are of each.
    pub stories: &'a [(i32, usize)],
    pub document: Values<'a>,
    pub frames: &'a [Values<'a>],
    /// Other parts: the name of each, its number and its data.
    pub parts: &'a [(&'a [u8; 4], u16, Vec<u8>)],
    /// Streams beside this one.
    pub streams: &'a [(&'a str, Vec<u8>)],
}

pub(crate) const PLAIN: Extra<'_> = Extra {
    fonts: &[("Times New Roman", 1), ("Arial", 2), ("Symbol", 5)],
    styles: &[("", -1, &[(12, Long(12 * POINT))], &[])],
    stories: &[],
    document: &[],
    frames: &[],
    parts: &[],
    streams: &[],
};

/// A point in the unit of these files.
pub(crate) const POINT: i32 = 12700;

/// Pages of 512 bytes with how stretches of the stream look.
fn pages(kind: &'static [u8; 4], runs: &[(usize, Vec<u8>)], out: &mut Vec<([u8; 4], u16, Vec<u8>)>) {
    let mut at = TEXT;
    for (number, runs) in runs.chunks(4).enumerate() {
        let mut page = words(&[runs.len() as u16, 1]);
        page.extend(longs(&[at as u32]));
        for (len, _) in runs {
            at += len;
            page.extend(longs(&[at as u32]));
        }
        let mut place = 512;
        let mut said = Vec::new();
        for (_, look) in runs {
            place -= if look.len() > 4 { look.len() } else { 0 };
            page.extend(words(&[if look.len() > 4 { place as u16 } else { 0 }]));
            if look.len() > 4 {
                said.splice(0..0, look.iter().copied());
            }
        }
        assert!(page.len() <= place, "too much for a page");
        page.resize(place, 0);
        page.extend(said);
        out.push((*kind, number as u16, page));
    }
}

/// Where the text starts in the stream.
const TEXT: usize = 0x400;

/// The stream of a document.
pub(crate) fn stream(paragraphs: &[Para<'_>], extra: Extra<'_>) -> Vec<u8> {
    let mut text = Vec::new();
    let (mut looks, mut stands, mut lens) = (Vec::new(), Vec::new(), Vec::new());
    for (stand, pieces) in paragraphs {
        let start = text.len();
        for (piece, look) in *pieces {
            let piece: Vec<u16> = piece.encode_utf16().collect();
            looks.push((2 * piece.len(), block(look)));
            text.extend(words(&piece));
        }
        text.extend(words(&[13]));
        looks.push((2, block(pieces.last().map_or(&[], |piece| piece.1))));
        stands.push((text.len() - start, block(stand)));
        lens.push((text.len() - start) as u32 / 2);
    }
    let mut parts = vec![(*b"TEXT", 0, text)];
    pages(b"FDPP", &stands, &mut parts);
    pages(b"FDPC", &looks, &mut parts);
    let names: Vec<_> = extra.styles.iter().map(|style| name(style.0, &style.1.to_le_bytes())).collect();
    let said = extra.styles.iter().flat_map(|style| [style.2, style.3]);
    let said: Vec<_> = said.map(|values| [words(&[values.len() as u16]), block(values)].concat()).collect();
    parts.push((*b"STSH", 0, items(&names)));
    parts.push((*b"STSH", 1, items(&said)));
    let fonts: Vec<_> = extra.fonts.iter().map(|font| name(font.0, &[0, 0, font.1, 2])).collect();
    parts.push((*b"FONT", 0, items(&fonts)));
    let mut lens = lens.into_iter();
    let all = [(1, paragraphs.len())];
    let stories = if extra.stories.is_empty() { &all[..] } else { extra.stories };
    let mut list: Vec<u32> = stories.iter().map(|story| lens.by_ref().take(story.1).sum()).collect();
    list.push(0);
    let kinds: Vec<[(u8, V<'_>); 1]> = stories.iter().map(|story| [(0, Long(story.0))]).collect();
    let kinds: Vec<Values<'_>> = kinds.iter().map(|kind| &kind[..]).collect();
    parts.push((*b"STRS", 0, places(&list, &kinds)));
    let mut frames = words(&[extra.frames.len() as u16]);
    frames.extend(extra.frames.iter().flat_map(|frame| block(frame)));
    parts.push((*b"FRAM", 0, frames));
    parts.push((*b"DOP ", 0, block(extra.document)));
    parts.extend(extra.parts.iter().map(|(name, number, data)| (**name, *number, data.clone())));

    let mut out = b"CHNKWKS ".to_vec();
    out.extend(words(&[4, 8, parts.len() as u16]));
    out.resize(24, 0);
    let mut at = TEXT;
    let mut body = Vec::new();
    let mut lists = parts.chunks(20).peekable();
    let mut more = Vec::new();
    // The list has a block at the start, and the others behind all parts.
    let end = TEXT + parts.iter().map(|part| part.2.len()).sum::<usize>();
    while let Some(list) = lists.next() {
        let next = if lists.peek().is_some() { (end + more.len()) as u32 } else { u32::MAX };
        let mut entries = words(&[0x1f8, list.len() as u16]);
        entries.extend(longs(&[next]));
        for (n, (name, number, data)) in list.iter().enumerate() {
            // Some have a name of their own behind them.
            let own: &[u8] = if n == 1 { b"\x02\0a\0b\0\0\0" } else { b"" };
            entries.extend(words(&[24 + own.len() as u16]));
            entries.extend(name);
            entries.extend(words(&[*number]));
            entries.extend(longs(&[1]));
            entries.extend(name);
            entries.extend(longs(&[at as u32, data.len() as u32]));
            entries.extend(own);
            at += data.len();
            body.extend(data);
        }
        if out.len() == 24 {
            out.extend(entries);
            assert!(out.len() <= TEXT);
            out.resize(TEXT, 0);
        } else {
            more.extend(entries);
        }
    }
    [out, body, more].concat()
}

/// A document.
pub(crate) fn file(paragraphs: &[Para<'_>], extra: Extra<'_>) -> Vec<u8> {
    let mut streams = vec![("CONTENTS", stream(paragraphs, extra))];
    streams.extend(extra.streams.iter().cloned());
    ole(&streams)
}

/// Files with much of what the reader knows.
pub(crate) fn all() -> Vec<Vec<u8>> {
    let bold: Values<'_> = &[(2, Yes), (12, Long(14 * POINT)), (36, Bytes(b"\0\x18\x01\0\x08\x18\x01\0"))];
    let sign: Values<'_> = &[(36, Bytes(b"\0\x18\x02\0"))];
    let tabs: Values<'_> =
        &[(39, Byte(1)), (40, Block(&[(0, Long(72 * POINT)), (1, Byte(1)), (2, Byte(b'.'))]))];
    let paragraphs: &[Para<'_>] = &[
        (&[(4, Byte(2)), (25, Byte(1)), (50, Block(tabs))], &[("One ", &[]), ("two\tthree", bold)]),
        (&[(20, Long(0x2_0002)), (13, Long(36 * POINT)), (12, Long(-18 * POINT))], &[("A number", &[])]),
        (&[(20, Long(0x2_0002)), (21, Long(2))], &[("The next", &[(30, Byte(3)), (46, Long(0xff))])]),
        (&[(3, Byte(1)), (20, Long(0xa7))], &[("a\u{b7}", sign), ("\u{c}more", &[(4, Yes)])]),
        (
            &[(30, Byte(3)), (31, Long(0)), (32, Byte(3)), (33, Long(POINT)), (35, Long(0)), (37, Byte(4))],
            &[("*", &[(0, Byte(2))]), ("*", &[(0, Byte(2))]), ("end", &[])],
        ),
        (&[], &[("Page ", &[]), ("#", &[(0, Byte(5)), (34, Long(-1))])]),
        (&[], &[("foot", &[])]),
        (&[], &[("a cell", &[])]),
        (&[], &[]),
        (&[], &[("a box", bold)]),
    ];
    let cell: Values<'_> = &[
        (4, Long(144 * POINT)),
        (5, Long(20 * POINT)),
        (7, Long(5 * POINT)),
        (29, Long(0)),
        (30, Long(0xffffff)),
        (31, Byte(1)),
        (32, Long(0xff)),
        (33, Byte(1)),
        (34, Byte(20)),
    ];
    let objects = places(
        &[0, 1, 5],
        &[
            &[(0, Byte(2)), (1, Long(72 * POINT)), (2, Long(36 * POINT)), (3, Long(1))],
            &[(0, Byte(3)), (3, Long(2))],
        ],
    );
    // The objects stand behind the four paragraphs before them.
    let before: u32 = 14 + 9 + 9 + 8;
    let objects = [&objects[..12], &longs(&[before, before + 1, before + 5]), &objects[24..]].concat();
    let picture = [&b"MEF4"[..], &[0; 8], &longs(&[72 * 12700, 36 * 12700]), &metafile()[8..]].concat();
    let placeable = [&[0xd7, 0xcd, 0xc6, 0x9a][..], &[0; 18], &metafile()[8..]].concat();
    let parts = [
        (b"EOBJ", 0, objects),
        (b"TCD ", 3, places(&[7, 8], &[&[]])),
        (b"MCLD", 0, tables(&[(9, &[cell, &[(4, Long(72 * POINT))]])])),
        (b"PICT", 4, picture),
        (b"BMKT", 0, longs(&[1, 0])),
    ];
    let extra = Extra {
        styles: &[
            ("", -1, &[(12, Long(12 * POINT)), (36, Bytes(b"\0\x18\0\0"))], &[]),
            ("", -2, &[(2, Yes)], &[(18, Long(12 * POINT)), (24, Yes)]),
            ("My own", 0, &[(3, Yes)], &[(14, Long(9 * POINT))]),
        ],
        stories: &[(1, 5), (6, 1), (7, 1), (5, 2), (5, 1)],
        document: &[(0, Long(595 * POINT)), (1, Long(842 * POINT)), (3, Long(50 * POINT)), (8, Byte(1))],
        frames: &[
            &[(0, Long(0xffff)), (1, Byte(6)), (5, Long(30 * POINT)), (7, Long(20 * POINT))],
            &[(0, Long(0xffff)), (1, Byte(7)), (5, Long(782 * POINT)), (7, Long(20 * POINT))],
            &[(1, Byte(12)), (17, Bytes(&[2, 0, 0, 0, 0])), (24, Byte(3)), (42, Byte(9)), (44, Byte(2))],
            &[(1, Byte(3)), (6, Long(72 * POINT)), (7, Long(36 * POINT)), (12, Part(b"PICT", 4))],
            &[(0, Long(1)), (1, Byte(9)), (24, Byte(4))],
        ],
        parts: &parts,
        streams: &[("Object 1/CONTENTS", placeable)],
        ..PLAIN
    };
    vec![
        file(paragraphs, extra),
        file(paragraphs, PLAIN),
        file(&paragraphs[..1], Extra { stories: &[(1, 1)], ..extra }),
    ]
}
