//! Writing PNG files (W3C, Portable Network Graphics).

use docmeleon_packing::checksum::crc32;
use miniz_oxide::deflate::compress_to_vec_zlib;

use crate::image::{Dot, Dots, Image};

/// The PNG file of a bitmap, or the JPEG file that it is. `size` is how many points it is wide and high.
pub(crate) fn file(image: &Image, size: Option<[f64; 2]>) -> Vec<u8> {
    let (depth, kind, rows, colors) = match &image.dots {
        Dots::Jpeg(data) => return data.clone(),
        Dots::Few(numbers, colors) => {
            let depth = match colors.len() {
                0..=2 => 1,
                3..=4 => 2,
                5..=16 => 4,
                _ => 8,
            };
            (depth, 3, few(numbers, image.width, depth), &colors[..])
        }
        Dots::Full(dots) => {
            let has_clear = dots.iter().any(|dot| dot[3] != 255);
            (
                8,
                if has_clear { 6 } else { 2 },
                full(dots, image.width, if has_clear { 4 } else { 3 }),
                &[][..],
            )
        }
    };
    let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
    let mut head = Vec::with_capacity(13);
    head.extend((image.width as u32).to_be_bytes());
    head.extend((image.height as u32).to_be_bytes());
    head.extend([depth as u8, kind, 0, 0, 0]);
    chunk(&mut out, b"IHDR", &head);
    if let Some([width, height]) = size {
        // Dots in a metre.
        let per =
            |dots: usize, points: f64| (dots as f64 / points * 72.0 / 0.0254).round().clamp(1.0, 1e9) as u32;
        let (x, y) = (per(image.width, width), per(image.height, height));
        chunk(&mut out, b"pHYs", &[&x.to_be_bytes()[..], &y.to_be_bytes(), &[1]].concat());
    }
    if kind == 3 {
        let all = if colors.is_empty() { &[crate::image::BLACK][..] } else { colors };
        chunk(&mut out, b"PLTE", &all.iter().flat_map(|dot| [dot[0], dot[1], dot[2]]).collect::<Vec<_>>());
        if let Some(last) = all.iter().rposition(|dot| dot[3] != 255) {
            chunk(&mut out, b"tRNS", &all[..=last].iter().map(|dot| dot[3]).collect::<Vec<_>>());
        }
    }
    chunk(&mut out, b"IDAT", &compress_to_vec_zlib(&rows, 6));
    chunk(&mut out, b"IEND", &[]);
    out
}

fn chunk(out: &mut Vec<u8>, name: &[u8; 4], data: &[u8]) {
    out.extend((data.len() as u32).to_be_bytes());
    let start = out.len();
    out.extend(name);
    out.extend(data);
    out.extend(crc32(&out[start..]).to_be_bytes());
}

/// Rows of numbers, each as they are.
fn few(numbers: &[u8], width: usize, depth: usize) -> Vec<u8> {
    let mut out = Vec::with_capacity(numbers.len() * depth / 8 + numbers.len() / width.max(1) * 2);
    for row in numbers.chunks(width.max(1)) {
        out.push(0);
        for part in row.chunks(8 / depth) {
            let byte = part.iter().fold(0, |byte: u16, &number| byte << depth | u16::from(number));
            out.push((byte << (depth * (8 / depth - part.len()))) as u8);
        }
    }
    out
}

/// Rows of colours, each as what it differs from the dot before or the row above, whichever is less.
fn full(dots: &[Dot], width: usize, each: usize) -> Vec<u8> {
    let len = width * each;
    let mut out = Vec::with_capacity(dots.len() * each + dots.len() / width.max(1));
    let (mut above, mut row) = (vec![0_u8; len], Vec::with_capacity(len));
    for line in dots.chunks(width.max(1)) {
        row.clear();
        row.extend(line.iter().flat_map(|dot| &dot[..each]));
        let before = |at: usize| if at < each { 0 } else { row[at - each] };
        let sum = |of: &dyn Fn(usize) -> u8| -> u64 {
            (0..len).map(|at| u64::from(row[at].wrapping_sub(of(at)).cast_signed().unsigned_abs())).sum()
        };
        let is_up = sum(&|at| above[at]) < sum(&before);
        out.push(if is_up { 2 } else { 1 });
        out.extend((0..len).map(|at| row[at].wrapping_sub(if is_up { above[at] } else { before(at) })));
        std::mem::swap(&mut above, &mut row);
    }
    out
}
