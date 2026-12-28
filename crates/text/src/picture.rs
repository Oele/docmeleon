//! How large a picture is by itself, as its file says.

use docmeleon_core::{Length, Unit};

use crate::{Picture, PictureKind};

/// Dots to the inch where a picture does not say how many, or says something that cannot be.
const USUAL_DOTS: i64 = 96;

impl Picture {
    /// How wide and high the picture is by itself, as programs take it: by its dots if it does not say more. None if that is not
    /// easily found, as in a Windows metafile.
    pub fn natural_size(&self) -> Option<[Length; 2]> {
        let data = &self.data[..];
        let sides = match self.kind {
            PictureKind::Png => png(data)?,
            PictureKind::Jpeg => jpeg(data)?,
            PictureKind::Gif => [little_word(data, 6)?, little_word(data, 8)?].map(|n| dots(n, 0, 1)),
            PictureKind::Emf => {
                // Its frame, in hundredths of a millimetre.
                let side = |from: usize| Some(little(data, from + 8)? - little(data, from)?);
                [side(24)?, side(28)?].map(|n| Length::new(n, Unit::per_inch(2540)))
            }
            PictureKind::Pict => {
                let side = |from: usize| Some(big_word(data, from + 4)? - big_word(data, from)?);
                [side(4)?, side(2)?].map(Length::points)
            }
            PictureKind::Dib => {
                let head = little(data, 0)?;
                let (width, height) = match head {
                    12 => (little_word(data, 4)?, little_word(data, 6)?),
                    _ => (little(data, 4)?, little(data, 8)?.abs()),
                };
                let per_metre = |at| little(data, at).filter(|_| head >= 40).unwrap_or(0);
                [dots(width, per_metre(24) * 254, 10_000), dots(height, per_metre(28) * 254, 10_000)]
            }
            _ => return None,
        };
        sides.iter().all(|side| *side > Length::ZERO).then_some(sides)
    }
}

/// How long so many dots are, with `per` of them in `inches` inches.
fn dots(n: i64, per: i64, inches: i64) -> Length {
    let is_likely = (10 * inches..=10_000 * inches).contains(&per);
    let (per, inches) = if is_likely { (per, inches) } else { (USUAL_DOTS, 1) };
    Length::from_smallest(Length::PER_INCH).scaled(n.saturating_mul(inches), per)
}

fn little(data: &[u8], at: usize) -> Option<i64> {
    let bytes = data.get(at..at + 4)?;
    Some(i32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]).into())
}

fn little_word(data: &[u8], at: usize) -> Option<i64> {
    data.get(at..at + 2).map(|bytes| u16::from_le_bytes([bytes[0], bytes[1]]).into())
}

fn big_word(data: &[u8], at: usize) -> Option<i64> {
    data.get(at..at.checked_add(2)?).map(|bytes| u16::from_be_bytes([bytes[0], bytes[1]]).into())
}

fn png(data: &[u8]) -> Option<[Length; 2]> {
    let number = |at: usize| Some(big_word(data, at)? << 16 | big_word(data, at + 2)?);
    let (width, height) = (number(16)?, number(20)?);
    let mut at = 8usize;
    // Its chunks, until the one with the dots.
    while let (Some(size), Some(name)) = (number(at), data.get(at + 4..at + 8)) {
        if name == b"pHYs" && data.get(at + 16) == Some(&1) {
            let of = |n: i64, per_metre: i64| dots(n, per_metre * 254, 10_000);
            return Some([of(width, number(at + 8)?), of(height, number(at + 12)?)]);
        }
        if name == b"IDAT" {
            break;
        }
        at = at.checked_add(size as usize)?.checked_add(12)?;
    }
    Some([width, height].map(|n| dots(n, 0, 1)))
}

fn jpeg(data: &[u8]) -> Option<[Length; 2]> {
    // How many dots there are in how many inches, across and down.
    let (mut at, mut per) = (2, [(0, 1); 2]);
    loop {
        let marker = *data.get(at + 1).filter(|_| data[at] == 0xff)?;
        if marker == 0xff {
            at += 1;
            continue;
        }
        let part = data.get(at + 4..)?;
        match marker {
            0xe0 if part.starts_with(b"JFIF\0") => {
                let given = [big_word(part, 8)?, big_word(part, 10)?];
                per = match part.get(7)? {
                    1 => given.map(|n| (n, 1)),
                    // To the centimetre.
                    2 => given.map(|n| (n * 254, 100)),
                    _ => per,
                };
            }
            0xc0..=0xcf if !matches!(marker, 0xc4 | 0xc8 | 0xcc) => {
                let (height, width) = (big_word(part, 1)?, big_word(part, 3)?);
                return Some([dots(width, per[0].0, per[0].1), dots(height, per[1].0, per[1].1)]);
            }
            0xda => return None,
            _ => {}
        }
        at += 2 + big_word(data, at + 2)? as usize;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn size(kind: PictureKind, data: &[u8]) -> Option<[Length; 2]> {
        Picture { kind, data: data.into() }.natural_size()
    }

    #[test]
    fn natural_sizes() {
        let points = |width: i64, height: i64| Some([Length::points(width), Length::points(height)]);
        let mut png = b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR\0\0\0\x60\0\0\0\x30\x08\0\0\0\0crc.".to_vec();
        assert_eq!(size(PictureKind::Png, &png), points(72, 36));
        png.extend(b"\0\0\0\x09pHYs\0\0\x1e\xc3\0\0\x1e\xc3\x01crc.");
        assert_eq!(size(PictureKind::Png, &png).unwrap()[0].in_units(Unit::POINT), 35);
        let mut jpeg = *b"\xff\xd8\xff\xe0\0\x10JFIF\0\x01\x01\x01\0\x90\0\x48\0\0\xff\xc0\0\x0b\x08\0\x48\0\x90\x01\x01\x11\0";
        assert_eq!(size(PictureKind::Jpeg, &jpeg), points(72, 72));
        // One dot to the inch says that dots are as high as wide.
        jpeg[14..18].copy_from_slice(&[0, 1, 0, 1]);
        assert_eq!(size(PictureKind::Jpeg, &jpeg), points(108, 54));
        assert_eq!(size(PictureKind::Gif, b"GIF89a\xc0\0\x60\0"), points(144, 72));
        assert_eq!(size(PictureKind::Pict, &[0, 0, 0, 0, 0, 0, 0, 36, 0, 72]), points(72, 36));
        let words = [40, 96, -48, 0, 0, 0, 0, 0].map(i32::to_le_bytes).concat();
        assert_eq!(size(PictureKind::Dib, &words), points(72, 36));
        use PictureKind::*;
        for kind in [Png, Jpeg, Gif, Emf, Dib, Pict, Tiff] {
            for end in 0..40 {
                size(kind, &[0xff; 40][..end]);
                size(kind, &jpeg[..end.min(jpeg.len())]);
                size(kind, &png[..end]);
            }
        }
    }
}
