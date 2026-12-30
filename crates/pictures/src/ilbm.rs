//! Pictures of the Amiga: forms `ILBM` of IFF (Electronic Arts, *"ILBM" IFF Interleaved Bitmap*, 1986, with the changes of Commodore of
//! 1988), in which each row has all first bits of its dots, then all second bits, and so on.

use docmeleon_core::{Budget, Error};
use docmeleon_packing::iff::{Form, Name};

use crate::bytes::Bytes;
use crate::draw::{Blend, Drawing};
use crate::image::{BLACK, CLEAR, Dot, Dots, Image};
use crate::shape::{Matrix, Rect};

const PICTURE: Name = *b"ILBM";
/// Bits of the mode of the screen: a dot changes one colour of the dot before it, or is half as light as another.
const HOLD: u32 = 0x800;
const HALF: u32 = 0x80;
/// How there can be holes in it: by a bitmap that says where, or where the dots have a certain number.
const MASK: u8 = 1;
const NUMBER: u8 = 2;
/// How wide screens were: 640 dots in 8 inches.
const SCREEN: f64 = 8.0;
/// With so many bits a dot is a colour and not the number of one.
const DEEP: usize = 24;

/// Draws one that is a picture by itself.
pub(crate) fn draw(data: &[u8], out: &mut Drawing) -> Result<(), Error> {
    let form = Form::of(data).filter(|form| form.name == PICTURE).ok_or(Error::NotThisFormat)?;
    let (mut head, mut colors, mut mode, mut body) = (None, None, None, None);
    for chunk in form.chunks {
        match &chunk.name {
            b"BMHD" => head = Head::read(chunk.data),
            b"CMAP" => colors = Some(palette(chunk.data)),
            b"CAMG" => mode = Bytes::new(chunk.data).big_long(),
            b"BODY" => {
                body = Some(chunk.data);
                break;
            }
            _ => {}
        }
    }
    let head = head.ok_or(Error::NotThisFormat)?;
    out.frame = Rect::of([0.0; 2], [head.width as f64, head.height as f64]);
    out.per_inch = Some(head.per_inch());
    let body = head.rows(body.unwrap_or_default(), out)?;
    // Without a mode, six bits are most likely those of a screen that holds colours.
    let mode = mode.unwrap_or(if head.planes == 6 && colors.as_ref().is_none_or(|all| all.len() <= 16) {
        HOLD
    } else {
        0
    });
    let image = head.image(&body, colors, mode, &mut out.budget)?;
    out.image(image, Matrix::SAME, Blend::Over)
}

/// The colours. Those of the first machines have four bits, which stand in the upper half.
fn palette(data: &[u8]) -> Vec<Dot> {
    let is_short = data.iter().all(|byte| byte & 15 == 0);
    let whole = |byte: u8| if is_short { byte | byte >> 4 } else { byte };
    data.as_chunks::<3>()
        .0
        .iter()
        .take(256)
        .map(|color| {
            let [r, g, b] = color.map(whole);
            [r, g, b, 255]
        })
        .collect()
}

struct Head {
    width: usize,
    height: usize,
    planes: usize,
    holes: u8,
    is_packed: bool,
    /// The number that dots in holes have.
    clear: usize,
    /// How wide a dot is to how high.
    aspect: [u8; 2],
    screen: u16,
}

impl Head {
    fn read(data: &[u8]) -> Option<Head> {
        let mut bytes = Bytes::new(data);
        let [width, height] = [bytes.big()?, bytes.big()?].map(usize::from);
        bytes.take(4)?;
        let [planes, holes, packing, _] = *bytes.take(4)?.first_chunk()?;
        let head = Head {
            width,
            height,
            planes: planes.into(),
            holes,
            is_packed: packing == 1,
            clear: bytes.big().unwrap_or(0).into(),
            aspect: [bytes.byte().unwrap_or(1), bytes.byte().unwrap_or(1)],
            screen: bytes.big().unwrap_or(0),
        };
        (width > 0 && height > 0 && matches!(planes, 1..=8 | 24) && packing <= 1).then_some(head)
    }

    /// How many dots go in an inch, across and down.
    fn per_inch(&self) -> [f64; 2] {
        let across = if (160..=1600).contains(&self.screen) { f64::from(self.screen) / SCREEN } else { 80.0 };
        let [x, y] = self.aspect.map(f64::from);
        let down = across * x / y;
        [across, if (0.2..=5.0).contains(&(down / across)) { down } else { across }]
    }

    fn row_len(&self) -> usize {
        self.width.div_ceil(16) * 2
    }

    /// How many bitmaps there are, with that of the holes.
    fn layers(&self) -> usize {
        self.planes + usize::from(self.holes == MASK)
    }

    /// The rows as they are without packing. Those that are not there are 0.
    fn rows(&self, body: &[u8], out: &mut Drawing) -> Result<Vec<u8>, Error> {
        let len = self.row_len() * self.layers() * self.height;
        out.budget.memory(len)?;
        out.budget.work(len + body.len())?;
        let mut rows = Vec::with_capacity(len);
        if self.is_packed {
            let mut bytes = Bytes::new(body);
            while rows.len() < len {
                // So many bytes as they are, or one byte so many times.
                let Some(count) = bytes.byte() else { break };
                match count {
                    0..=127 => {
                        let there = bytes.rest();
                        let count = (usize::from(count) + 1).min(there.len());
                        rows.extend(&there[..count]);
                        bytes.at += count;
                    }
                    128 => {}
                    129.. => {
                        let Some(byte) = bytes.byte() else { break };
                        rows.resize(rows.len() + 257 - usize::from(count), byte);
                    }
                }
            }
        } else {
            rows.extend(&body[..len.min(body.len())]);
        }
        if rows.len() < len {
            out.damage();
        }
        rows.resize(len, 0);
        Ok(rows)
    }

    fn image(
        &self,
        rows: &[u8],
        colors: Option<Vec<Dot>>,
        mode: u32,
        budget: &mut Budget,
    ) -> Result<Image, Error> {
        let holds = mode & HOLD != 0 && matches!(self.planes, 6 | 8);
        let has_mask = self.holes == MASK;
        let mut colors = colors.unwrap_or_else(|| {
            let most = (1_usize << self.planes.min(8)) - 1;
            (0..=most).map(|n| (n * 255 / most) as u8).map(|gray| [gray, gray, gray, 255]).collect()
        });
        if self.planes == 6 && mode & HALF != 0 && !holds {
            colors.resize(32, BLACK);
            colors.extend_from_within(..);
            for dot in &mut colors[32..] {
                *dot = [dot[0] / 2, dot[1] / 2, dot[2] / 2, 255];
            }
        }
        colors.resize(256, BLACK);
        if self.holes == NUMBER
            && self.planes < DEEP
            && !holds
            && let Some(dot) = colors.get_mut(self.clear)
        {
            *dot = CLEAR;
        }
        let is_full = self.planes == DEEP || holds || has_mask;
        let mut image = if is_full {
            Image::full(self.width, self.height, budget)?
        } else {
            Image::few(self.width, self.height, colors.clone(), budget)?
        };
        budget.work(self.width.saturating_mul(self.height).saturating_mul(self.layers()))?;
        let row_len = self.row_len();
        for (y, row) in rows.chunks_exact(row_len * self.layers()).enumerate() {
            let bit = |plane: usize, x: usize| row[plane * row_len + x / 8] >> (7 - x % 8) & 1;
            let number = |from: usize, count: usize, x: usize| {
                (0..count).fold(0_u8, |number, plane| number | bit(from + plane, x) << plane)
            };
            let from = y * self.width;
            match &mut image.dots {
                Dots::Few(numbers, _) => {
                    for (x, to) in numbers[from..][..self.width].iter_mut().enumerate() {
                        *to = number(0, self.planes, x);
                    }
                }
                Dots::Full(dots) => {
                    // The first dot of a row holds the colour of the border.
                    let mut last = colors[0];
                    for (x, to) in dots[from..][..self.width].iter_mut().enumerate() {
                        if self.planes == DEEP {
                            last = [number(0, 8, x), number(8, 8, x), number(16, 8, x), 255];
                        } else if holds {
                            let bits = self.planes - 2;
                            let value = number(0, bits, x);
                            // Four bits become eight by being there twice. Of six the lowest two stay what they were.
                            let whole = |old: u8| if bits == 4 { value * 17 } else { value << 2 | old & 3 };
                            match number(bits, 2, x) {
                                0 => last = colors[usize::from(value)],
                                1 => last[2] = whole(last[2]),
                                2 => last[0] = whole(last[0]),
                                _ => last[1] = whole(last[1]),
                            }
                        } else {
                            last = colors[usize::from(number(0, self.planes, x))];
                        }
                        *to = if has_mask && bit(self.planes, x) == 0 { CLEAR } else { last };
                    }
                }
                Dots::Jpeg(_) => {}
            }
        }
        Ok(image)
    }
}
