//! Pictures in the text: files of the program for sketches.

use super::parts::Parts;
use crate::bytes::Bytes;

/// The numbers of the parts of an object: a file, and in it a sketch.
const FILE: u32 = 0x1000_0144;
const SKETCH: u32 = 0x1000_007d;

/// How long the head of the dots is, and that of a picture of Windows.
const HEAD: usize = 40;

/// The dots of a sketch.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Dots<'a> {
    width: usize,
    height: usize,
    /// How many bits a dot has.
    bits: usize,
    is_packed: bool,
    data: &'a [u8],
    /// Something of the picture at its sides is not shown.
    pub(crate) is_cut: bool,
}

impl<'a> Dots<'a> {
    /// Those of the object at a place, if it is a sketch.
    pub(crate) fn of(parts: &Parts<'a>, place: usize) -> Option<Dots<'a>> {
        let file = parts.of_object(place)?.get(FILE)?.rest();
        Dots::read(Parts::inner(file)?.get(SKETCH)?)
    }

    fn read(mut from: Bytes<'a>) -> Option<Dots<'a>> {
        // How large it is shown and where; the size in the text says the first of it.
        from.take(18)?;
        let start = from.rest();
        let mut from = Bytes::at(start, 0)?;
        let len = from.size()?;
        let head = from.size()?;
        let [width, height] = [from.size()?, from.size()?];
        from.take(8)?;
        let bits = from.size()?;
        from.take(8)?;
        let is_packed = from.long()? != 0;
        let data = start.get(head..len.min(start.len()))?;
        let is_likely = (1..=0x4000).contains(&width) && (1..=0x4000).contains(&height);
        if !is_likely || !matches!(bits, 1 | 2 | 4 | 8) {
            return None;
        }
        let cuts = Bytes::at(start, len).and_then(|mut from| {
            from.take(4)?;
            from.take(16)
        });
        let is_cut = cuts.is_some_and(|cuts| cuts.iter().any(|&byte| byte != 0));
        Some(Dots { width, height, bits, is_packed, data, is_cut })
    }

    /// How many bits a dot gets in a picture of Windows.
    fn deep(&self) -> usize {
        if self.bits == 8 { 8 } else { 4 }
    }

    /// How many bytes a row of it has there.
    fn row(&self) -> usize {
        (self.width * self.deep()).div_ceil(32) * 4
    }

    /// How long that picture is, for whoever has to pay for it.
    pub(crate) fn dib_len(&self) -> usize {
        HEAD + (4 << self.deep()) + self.row() * self.height
    }

    /// The picture as Windows has it.
    pub(crate) fn to_dib(self) -> Vec<u8> {
        // Rows are filled up to whole longs.
        let row = (self.width * self.bits).div_ceil(32) * 4;
        let rows = self.unpacked(row * self.height);
        let mut out = Vec::with_capacity(self.dib_len());
        let long = |out: &mut Vec<u8>, n: usize| out.extend((n as u32).to_le_bytes());
        for n in [HEAD, self.width, self.height, 1 | self.deep() << 16, 0, self.row() * self.height] {
            long(&mut out, n);
        }
        out.resize(HEAD, 0);
        for number in 0..1_usize << self.deep() {
            let [red, green, blue] =
                if self.bits == 8 { color(number) } else { [gray(number, (1 << self.bits) - 1); 3] };
            out.extend([blue, green, red, 0]);
        }
        // From the bottom up; in a byte the first dot has the lowest bits, and in one of Windows the highest.
        for line in rows.chunks_exact(row).rev() {
            let dot = |at: usize| {
                let byte = line.get(at * self.bits / 8).copied().unwrap_or(0);
                byte >> (at * self.bits % 8) & (0xff >> (8 - self.bits))
            };
            let start = out.len();
            if self.bits == 8 {
                out.extend(&line[..self.width.min(line.len())]);
            } else {
                for at in (0..self.width).step_by(2) {
                    let second = if at + 1 < self.width { dot(at + 1) } else { 0 };
                    out.push(dot(at) << 4 | second);
                }
            }
            out.resize(start + self.row(), 0);
        }
        out
    }

    /// The rows, as many bytes as they have to be. What is not there is white.
    fn unpacked(&self, len: usize) -> Vec<u8> {
        let mut out = Vec::with_capacity(len);
        if self.is_packed {
            let mut from = self.data;
            while let [sign, rest @ ..] = from {
                if out.len() >= len {
                    break;
                }
                if *sign < 0x80 {
                    let Some(&byte) = rest.first() else { break };
                    out.resize((out.len() + usize::from(*sign) + 1).min(len), byte);
                    from = &rest[1..];
                } else {
                    let count = (256 - usize::from(*sign)).min(rest.len());
                    out.extend(&rest[..count.min(len - out.len())]);
                    from = &rest[count..];
                }
            }
        } else {
            out.extend(&self.data[..self.data.len().min(len)]);
        }
        out.resize(len, 0xff);
        out
    }
}

/// A gray, from black to white in so many steps. Of numbers beyond them there are none.
fn gray(number: usize, steps: usize) -> u8 {
    (number.min(steps) * 255 / steps) as u8
}

/// The parts of a colour that the palette has beside the six of its cube.
const BETWEEN: [u8; 10] = [0x11, 0x22, 0x44, 0x55, 0x77, 0x88, 0xaa, 0xbb, 0xdd, 0xee];

/// The colour with a number among the 256: a cube of six reds, greens and blues, and in the middle of it forty more, of grays and
/// of one of the three alone.
fn color(number: usize) -> [u8; 3] {
    let cube = |number: usize| [number % 6, number / 6 % 6, number / 36].map(|part| (part * 0x33) as u8);
    let one = |part: usize, value: u8| {
        let mut color = [0; 3];
        color[part] = value;
        color
    };
    match number {
        0..=107 => cube(number),
        108..=112 => [BETWEEN[number - 108]; 3],
        113..=127 => one((number - 113) / 5, BETWEEN[(number - 113) % 5]),
        128..=142 => one(2 - (number - 128) / 5, BETWEEN[(number - 128) % 5 + 5]),
        143..=147 => [BETWEEN[number - 143 + 5]; 3],
        _ => cube(number - 40),
    }
}
