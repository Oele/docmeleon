//! Bitmaps as Windows has them in memory, for one kind of screen: rows from the top, without the colours. Files want them as
//! Windows' bitmaps for any screen (DIB).

/// The colours of Windows on a screen with sixteen: blue, green, red.
const SIXTEEN: [[u8; 3]; 16] = [
    [0, 0, 0],
    [0, 0, 128],
    [0, 128, 0],
    [0, 128, 128],
    [128, 0, 0],
    [128, 0, 128],
    [128, 128, 0],
    [192, 192, 192],
    [128, 128, 128],
    [0, 0, 255],
    [0, 255, 0],
    [0, 255, 255],
    [255, 0, 0],
    [255, 0, 255],
    [255, 255, 0],
    [255, 255, 255],
];

/// A bitmap for one kind of screen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Bitmap<'a> {
    /// How many dots it is wide.
    pub width: u16,
    /// How many it is high.
    pub height: u16,
    /// How many bytes a row of a plane has.
    pub row: u16,
    /// How many planes there are: rows of each, one plane after the other.
    pub planes: u8,
    /// How many bits a dot has in each plane.
    pub bits: u8,
    /// The rows.
    pub data: &'a [u8],
}

impl<'a> Bitmap<'a> {
    /// Takes the 14 bytes that say what the bitmap is, and the rows after them.
    pub fn of(head: &[u8], data: &'a [u8]) -> Option<Bitmap<'a>> {
        let head = head.get(..14)?;
        let word = |at: usize| u16::from_le_bytes([head[at], head[at + 1]]);
        let bitmap =
            Bitmap { width: word(2), height: word(4), row: word(6), planes: head[8], bits: head[9], data };
        // Dots with their bits in a row, or four planes of one bit.
        let is_known = matches!((bitmap.planes, bitmap.bits), (1, 1 | 4 | 8 | 16 | 24 | 32) | (4, 1));
        let needs = usize::from(bitmap.width) * usize::from(bitmap.bits);
        let fits = needs > 0 && bitmap.height > 0 && needs <= usize::from(bitmap.row) * 8;
        (is_known && fits).then_some(bitmap)
    }

    /// How long the picture for any screen is, for whoever has to pay for it.
    pub fn dib_len(&self) -> usize {
        let bits = usize::from(self.planes) * usize::from(self.bits);
        let colors = if bits <= 8 { 4 << bits } else { 0 };
        40 + colors + (usize::from(self.width) * bits).div_ceil(32) * 4 * usize::from(self.height)
    }

    /// The same picture for any screen: a header of 40 bytes, the colours, and the rows from the bottom. What is not there is black.
    /// Of a picture with 256 colours only the twenty of Windows itself are known, and the others are shades of grey.
    pub fn to_dib(&self) -> Vec<u8> {
        let bits = usize::from(self.planes) * usize::from(self.bits);
        let (width, height) = (usize::from(self.width), usize::from(self.height));
        let mut out = Vec::with_capacity(self.dib_len());
        for n in [40, self.width.into(), self.height.into(), 1 | (bits as u32) << 16] {
            out.extend(u32::to_le_bytes(n));
        }
        out.resize(40, 0);
        if bits <= 8 {
            for color in 0..1usize << bits {
                out.extend(color_of(color, bits));
                out.push(0);
            }
        }
        let len = (width * bits).div_ceil(8);
        let row_len = usize::from(self.row);
        let mut line = vec![0; len];
        for y in (0..height).rev() {
            let plane = |plane: usize| {
                let start = (y * usize::from(self.planes) + plane) * row_len;
                self.data.get(start..).map_or(&[][..], |rest| &rest[..rest.len().min(row_len)])
            };
            line.fill(0);
            if self.planes == 1 {
                let row = plane(0);
                let len = len.min(row.len());
                line[..len].copy_from_slice(&row[..len]);
            } else {
                let planes = [0, 1, 2, 3].map(plane);
                for x in 0..width {
                    let bit =
                        |plane: usize| planes[plane].get(x / 8).map_or(0, |byte| byte >> (7 - x % 8) & 1);
                    // The planes of such a screen are blue, green, red and bright; the colours of a file count red first.
                    let color = bit(2) | bit(1) << 1 | bit(0) << 2 | bit(3) << 3;
                    line[x / 2] |= if x % 2 == 0 { color << 4 } else { color };
                }
            }
            out.extend_from_slice(&line);
            out.resize(out.len().next_multiple_of(4), 0);
        }
        out
    }
}

fn color_of(color: usize, bits: usize) -> [u8; 3] {
    match bits {
        1 => [color as u8 * 255; 3],
        4 => SIXTEEN[color],
        _ => match color {
            0..8 => SIXTEEN[color],
            248.. => SIXTEEN[color - 240],
            _ => [color as u8; 3],
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn head(sides: [u16; 3], planes: u8, bits: u8) -> Vec<u8> {
        let words = [0, sides[0], sides[1], sides[2]].into_iter().flat_map(u16::to_le_bytes);
        words.chain([planes, bits, 0, 0, 0, 0]).collect()
    }

    #[test]
    fn rows_turn_round_and_fill_up() {
        let bitmap = Bitmap::of(&head([9, 2, 2], 1, 1), &[0x80, 0, 1, 0x80]).unwrap();
        let dib = bitmap.to_dib();
        assert_eq!(
            (dib.len(), dib[..16].to_vec()),
            (bitmap.dib_len(), {
                let sides = [40, 0, 0, 0, 9, 0, 0, 0, 2, 0, 0, 0, 1, 0, 1, 0];
                sides.to_vec()
            })
        );
        assert_eq!(dib[40..48], [0, 0, 0, 0, 255, 255, 255, 0]);
        assert_eq!(dib[48..], [1, 0x80, 0, 0, 0x80, 0, 0, 0]);
    }

    #[test]
    fn four_planes_are_one() {
        // A blue dot, a bright red one and a white one.
        let bitmap = Bitmap::of(&head([3, 1, 2], 4, 1), &[0xa0, 0, 0x20, 0, 0x60, 0, 0x60, 0]).unwrap();
        let dib = bitmap.to_dib();
        assert_eq!(dib[40 + 64..], [0x49, 0xf0, 0, 0]);
        assert_eq!((dib[40 + 4 * 4..][..4].to_vec(), dib.len()), (vec![128, 0, 0, 0], bitmap.dib_len()));
    }

    #[test]
    fn what_is_not_there_is_black_and_what_cannot_be_is_none() {
        let bitmap = Bitmap::of(&head([2, 2, 2], 1, 8), &[1, 255]).unwrap();
        let dib = bitmap.to_dib();
        assert_eq!(dib[40 + 1024..], [0, 0, 0, 0, 1, 255, 0, 0]);
        assert_eq!(dib[40 + 1020..][..4], [255, 255, 255, 0]);
        for (sides, planes, bits) in
            [([0, 1, 2], 1, 1), ([17, 1, 2], 1, 1), ([1, 1, 2], 1, 3), ([1, 1, 2], 4, 8)]
        {
            assert_eq!(Bitmap::of(&head(sides, planes, bits), &[]), None);
        }
    }
}
