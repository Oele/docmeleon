//! Pictures of our own making, byte by byte.
#![allow(dead_code)]

use docmeleon_core::Limits;
use docmeleon_pictures::{Converted, Form, Kind, convert};

/// Numbers with their highest byte first, as a Macintosh has them.
pub(crate) fn big(numbers: &[i32]) -> Vec<u8> {
    numbers.iter().flat_map(|&n| (n as u16).to_be_bytes()).collect()
}

/// Numbers with their lowest byte first, as a PC has them.
pub(crate) fn little(numbers: &[i32]) -> Vec<u8> {
    numbers.iter().flat_map(|&n| (n as u16).to_le_bytes()).collect()
}

/// A picture of QuickDraw, version 1: `frame` is top, left, bottom, right.
pub(crate) fn pict1(frame: [i32; 4], codes: &[Vec<u8>]) -> Vec<u8> {
    [&[0, 0][..], &big(&frame), &[0x11, 1], &codes.concat(), &[0xff]].concat()
}

/// The same of version 2, in which every code begins at an even place.
pub(crate) fn pict2(frame: [i32; 4], codes: &[Vec<u8>]) -> Vec<u8> {
    let mut out = [&[0, 0][..], &big(&frame), &[0, 0x11, 2, 0xff, 0x0c, 0]].concat();
    out.extend([0; 24]);
    for code in codes {
        out.extend(code);
        out.resize(out.len().next_multiple_of(2), 0);
    }
    out.extend([0, 0xff]);
    out
}

/// A code of version 1 with what belongs to it.
pub(crate) fn code(code: u8, data: &[u8]) -> Vec<u8> {
    [&[code], data].concat()
}

/// A code of version 2.
pub(crate) fn wide(code: u16, data: &[u8]) -> Vec<u8> {
    [&code.to_be_bytes(), data].concat()
}

/// What a black and white bitmap of QuickDraw has after its code: rows that are not packed, put down in `to`.
pub(crate) fn bits(width: i32, rows: &[u16], to: [i32; 4], mode: i32) -> Vec<u8> {
    let high = rows.len() as i32;
    let rows: Vec<i32> = rows.iter().map(|&row| row.into()).collect();
    [big(&[2, 0, 0, high, width, 0, 0, high, width]), big(&to), big(&[mode]), big(&rows)].concat()
}

/// A metafile, `head` before it if it has a size.
pub(crate) fn wmf(records: &[Vec<u8>]) -> Vec<u8> {
    let body = [records.concat(), record(0, &[])].concat();
    let words = body.len() as u32 / 2 + 9;
    let mut out = little(&[1, 9, 0x300]);
    out.extend(words.to_le_bytes());
    out.extend(little(&[8]));
    out.extend(words.to_le_bytes());
    out.extend(little(&[0]));
    out.extend(body);
    out
}

/// The header of a file: its place (left, top, right, bottom), and how many units are an inch.
pub(crate) fn placed(place: [i32; 4], inch: i32, picture: Vec<u8>) -> Vec<u8> {
    let mut words = vec![0xcdd7, 0x9ac6, 0];
    words.extend(place);
    words.extend([inch, 0, 0]);
    let sum = words.iter().fold(0, |sum, &word| sum ^ (word & 0xffff));
    words.push(sum);
    [little(&words), picture].concat()
}

/// A record of a metafile.
pub(crate) fn record(function: i32, words: &[i32]) -> Vec<u8> {
    record_of(function, &little(words))
}

pub(crate) fn record_of(function: i32, data: &[u8]) -> Vec<u8> {
    let mut data = data.to_vec();
    data.resize(data.len().next_multiple_of(2), 0);
    [&(data.len() as u32 / 2 + 3).to_le_bytes()[..], &little(&[function]), &data].concat()
}

/// The window that a metafile is drawn in.
pub(crate) fn window(width: i32, height: i32) -> Vec<u8> {
    [record(0x20b, &[0, 0]), record(0x20c, &[height, width])].concat()
}

/// A bitmap of Windows with 24 bits for a dot, given from the top.
pub(crate) fn dib(rows: &[&[[u8; 3]]]) -> Vec<u8> {
    let mut out = 40_u32.to_le_bytes().to_vec();
    out.extend((rows[0].len() as u32).to_le_bytes());
    out.extend((rows.len() as u32).to_le_bytes());
    out.extend(little(&[1, 24]));
    out.extend([0; 24]);
    for row in rows.iter().rev() {
        let start = out.len();
        out.extend(row.iter().flat_map(|&[r, g, b]| [b, g, r]));
        out.resize(start + (out.len() - start).next_multiple_of(4), 0);
    }
    out
}

/// Puts down such a bitmap (left, top, width, height) in a way that `raster` tells.
pub(crate) fn stretch(raster: u32, to: [i32; 4], rows: &[&[[u8; 3]]]) -> Vec<u8> {
    let (width, height) = (rows[0].len() as i32, rows.len() as i32);
    let mut data = raster.to_le_bytes().to_vec();
    data.extend(little(&[0, height, width, 0, 0, to[3], to[2], to[1], to[0]]));
    data.extend(dib(rows));
    record_of(0xf43, &data)
}

/// WordPerfect's graphics: `version`, and the records after the head.
pub(crate) fn wpg(version: u8, records: &[Vec<u8>]) -> Vec<u8> {
    let head = [0xff, b'W', b'P', b'C', 16, 0, 0, 0, 1, 0x16, version, 0, 0, 0, 0, 0];
    [&head[..], &records.concat()].concat()
}

fn length(len: usize) -> Vec<u8> {
    if len < 255 { vec![len as u8] } else { [&[0xff][..], &(len as u16).to_le_bytes()].concat() }
}

/// A record of version 1.
pub(crate) fn one(kind: u8, data: &[u8]) -> Vec<u8> {
    [&[kind][..], &length(data.len()), data].concat()
}

/// A record of version 2 with those that belong to it.
pub(crate) fn two(kind: u8, children: &[Vec<u8>], data: &[u8]) -> Vec<u8> {
    [&[4, kind][..], &length(children.len()), &length(data.len()), data, &children.concat()].concat()
}

/// The first record of version 2, for a picture of this size in 1200ths of an inch.
pub(crate) fn start(width: i32, height: i32) -> Vec<u8> {
    let sides = little(&[0, 0, width, height]);
    two(1, &[], &[little(&[1200, 1200]), vec![0], sides.clone(), sides, vec![0, 0]].concat())
}

/// A number with a fraction, in two words.
pub(crate) fn fixed(number: f64) -> Vec<u8> {
    ((number * 65536.0) as i32).to_le_bytes().to_vec()
}

/// A metafile of GEM: what is drawn on (left, top, right, bottom), the page in tenths of millimetres, and its window: the lower left
/// corner and the upper right one.
pub(crate) fn gem(drawn: [i32; 4], page: [i32; 2], window: [i32; 4], records: &[Vec<u8>]) -> Vec<u8> {
    let mut head = vec![-1, 15, 101, 2];
    head.extend(drawn);
    head.extend(page);
    head.extend(window);
    head.push(0);
    [&little(&head)[..], &records.concat(), &[0xff, 0xff]].concat()
}

/// A record of it: what to do, which of a family, points and numbers.
pub(crate) fn call(code: i32, kind: i32, points: &[[i32; 2]], numbers: &[i32]) -> Vec<u8> {
    let head = little(&[code, points.len() as i32, numbers.len() as i32, kind]);
    [head, little(points.as_flattened()), little(numbers)].concat()
}

/// What is said of points, a byte each, as numbers.
pub(crate) fn marks(marks: &[u8]) -> Vec<i32> {
    marks.chunks(2).map(|two| i32::from(two[0]) | i32::from(*two.get(1).unwrap_or(&0)) << 8).collect()
}

/// A bitmap of GEM with dots of a 100th of an inch: how many planes, how long the piece is that is there again and again, how wide and
/// high, what the header has more, and the rows.
pub(crate) fn img(planes: i32, piece: i32, sides: [i32; 2], more: &[u8], rows: &[u8]) -> Vec<u8> {
    let len = 8 + more.len() as i32 / 2;
    [&big(&[1, len, planes, piece, 254, 254, sides[0], sides[1]])[..], more, rows].concat()
}

pub(crate) fn made(kind: Kind, data: &[u8]) -> Converted {
    let (made, losses) = convert(kind, data, &Limits::default()).unwrap();
    assert!(losses.is_empty(), "{losses:?}");
    made
}

/// The picture as text: an SVG file.
pub(crate) fn svg(kind: Kind, data: &[u8]) -> String {
    let made = made(kind, data);
    assert_eq!(made.form, Form::Svg);
    String::from_utf8(made.data).unwrap()
}

/// The dots of a PNG file, row by row, as red, green, blue and how much covers.
pub(crate) fn dots(png: &[u8]) -> Vec<Vec<[u8; 4]>> {
    let mut rest = png.strip_prefix(b"\x89PNG\r\n\x1a\n").unwrap();
    let (mut head, mut colors, mut clear, mut packed) = (vec![], vec![], vec![], vec![]);
    while let Some((len, after)) = rest.split_first_chunk::<4>() {
        let len = u32::from_be_bytes(*len) as usize;
        let (name, data) = (&after[..4], &after[4..4 + len]);
        match name {
            b"IHDR" => head = data.to_vec(),
            b"PLTE" => colors = data.to_vec(),
            b"tRNS" => clear = data.to_vec(),
            b"IDAT" => packed.extend(data),
            _ => {}
        }
        rest = &after[8 + len..];
    }
    let side = |at: usize| u32::from_be_bytes(head[at..at + 4].try_into().unwrap()) as usize;
    let (width, bits, kind) = (side(0), usize::from(head[8]), head[9]);
    let channels = [1, 0, 3, 1, 0, 0, 4][usize::from(kind)];
    let step = (bits * channels).div_ceil(8);
    let raw = miniz_oxide::inflate::decompress_to_vec_zlib(&packed).unwrap();
    let mut before = vec![0; (width * bits * channels).div_ceil(8)];
    let mut out = Vec::new();
    for row in raw.chunks(before.len() + 1) {
        let mut now = row[1..].to_vec();
        for at in 0..now.len() {
            let left = if at >= step { now[at - step] } else { 0 };
            now[at] = now[at].wrapping_add(match row[0] {
                0 => 0,
                1 => left,
                2 => before[at],
                filter => panic!("filter {filter}"),
            });
        }
        let dot = |x: usize| match kind {
            3 => {
                let n = usize::from(now[x * bits / 8] >> (8 - bits - x * bits % 8)) & ((1 << bits) - 1);
                [colors[3 * n], colors[3 * n + 1], colors[3 * n + 2], *clear.get(n).unwrap_or(&255)]
            }
            2 => [now[3 * x], now[3 * x + 1], now[3 * x + 2], 255],
            _ => now[4 * x..4 * x + 4].try_into().unwrap(),
        };
        out.push((0..width).map(dot).collect());
        before = now;
    }
    assert_eq!(out.len(), side(4));
    out
}

/// A chunk of IFF.
pub(crate) fn chunk(name: &[u8; 4], data: &[u8]) -> Vec<u8> {
    let mut chunk = [&name[..], &(data.len() as u32).to_be_bytes(), data].concat();
    chunk.resize(chunk.len().next_multiple_of(2), 0);
    chunk
}

/// A picture of the Amiga that is so wide and high and has so many bits for a dot; what holes there are, and how it is packed.
pub(crate) fn ilbm(
    [width, height]: [u16; 2],
    [planes, holes, packing]: [u8; 3],
    more: &[Vec<u8>],
    body: &[u8],
) -> Vec<u8> {
    let head = [width, height, 0, 0, u16::from_be_bytes([planes, holes]), u16::from_be_bytes([packing, 0])];
    let head = [head, [1, u16::from_be_bytes([5, 11]), 640, 200, 0, 0]].concat();
    let head: Vec<u8> = head[..10].iter().flat_map(|number| number.to_be_bytes()).collect();
    let chunks = [b"ILBM".to_vec(), chunk(b"BMHD", &head), more.concat(), chunk(b"BODY", body)].concat();
    chunk(b"FORM", &chunks)
}
