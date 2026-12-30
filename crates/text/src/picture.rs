//! What the bytes of a picture say: of which kind it is, and how large by itself.

use docmeleon_core::{Length, Unit};

use crate::{Picture, PictureKind};

/// Dots to the inch where a picture does not say how many, or says something that cannot be.
const USUAL_DOTS: i64 = 96;

/// What a file has before a picture of QuickDraw.
const PICT_HEAD: usize = 512;
/// How a Windows metafile starts that says its size, and how long that head is.
const PLACEABLE: [u8; 4] = [0xd7, 0xcd, 0xc6, 0x9a];
const PLACEABLE_HEAD: usize = 22;
/// How long the head of a bitmap's file is.
const BITMAP_HEAD: usize = 14;

impl PictureKind {
    /// The picture in a file, and its kind: by its first bytes, or else by how the file or its kind is called, such as "a.png" or
    /// "image/png". What only files have before a picture is taken off, as a [`Picture`] is without it.
    pub fn in_file<'d>(data: &'d [u8], called: &str) -> Option<(PictureKind, &'d [u8])> {
        let kind = match data {
            [0x89, b'P', b'N', b'G', ..] => PictureKind::Png,
            [0xff, 0xd8, 0xff, ..] => PictureKind::Jpeg,
            [0xd7, 0xcd, 0xc6, 0x9a, ..] | [1 | 2, 0, 9, 0, 0, 1 | 3, ..] => PictureKind::Wmf,
            [1, 0, 0, 0, ..] if data.get(40..44) == Some(b" EMF") => PictureKind::Emf,
            [b'B', b'M', ..] if data.len() > BITMAP_HEAD + 12 => PictureKind::Dib,
            [0xff, b'W', b'P', b'C', ..] => PictureKind::Wpg,
            [b'G', b'I', b'F', b'8', ..] => PictureKind::Gif,
            [b'F', b'O', b'R', b'M', _, _, _, _, b'I', b'L', b'B', b'M', ..] => PictureKind::Ilbm,
            [b'I', b'I', 42, 0, ..] | [b'M', b'M', 0, 42, ..] => PictureKind::Tiff,
            // How long its head is, its version, and which way y goes.
            [0xff, 0xff, 14..=0xff, 0, _, _, 0 | 2, 0, ..]
                if matches!(little_word(data, 4), Some(100..1000)) =>
            {
                PictureKind::Gem
            }
            _ if is_gem_image(data) => PictureKind::GemImage,
            _ if data.starts_with(b"<?xml") || data.starts_with(b"<svg") => {
                let start = &data[..data.len().min(1000)];
                return start.windows(4).any(|four| four == b"<svg").then_some((PictureKind::Svg, data));
            }
            _ if data.is_empty() => return None,
            _ => match &called.rsplit(['.', '/', '-']).next().unwrap_or_default().to_ascii_lowercase()[..] {
                "png" => PictureKind::Png,
                "jpg" | "jpeg" => PictureKind::Jpeg,
                "pct" | "pict" => PictureKind::Pict,
                "wmf" => PictureKind::Wmf,
                "emf" => PictureKind::Emf,
                "bmp" => PictureKind::Dib,
                "wpg" => PictureKind::Wpg,
                "gem" => PictureKind::Gem,
                "img" => PictureKind::GemImage,
                "gif" => PictureKind::Gif,
                "iff" | "ilbm" | "lbm" => PictureKind::Ilbm,
                "tif" | "tiff" => PictureKind::Tiff,
                "svg" => PictureKind::Svg,
                _ => return None,
            },
        };
        let head = match kind {
            PictureKind::Pict if data.len() > PICT_HEAD && data[..PICT_HEAD].iter().all(|&b| b == 0) => {
                PICT_HEAD
            }
            // By what stands after it: the size of the picture, and its version.
            PictureKind::Pict if matches!(data.get(522..526), Some([0x11, 1, ..] | [0, 0x11, 2, 0xff])) => {
                PICT_HEAD
            }
            PictureKind::Wmf if data.starts_with(&PLACEABLE) => PLACEABLE_HEAD,
            PictureKind::Dib if data.starts_with(b"BM") => BITMAP_HEAD,
            _ => 0,
        };
        Some((kind, data.get(head..)?))
    }
}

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
            PictureKind::Wpg => wpg(data)?,
            PictureKind::Gem => gem(data)?,
            PictureKind::GemImage => {
                // How large a dot is, in thousandths of a millimetre.
                let side = |at: usize| Some(dots(big_word(data, at + 4)?, 25_400, big_word(data, at)?));
                [side(8)?, side(10)?]
            }
            PictureKind::Ilbm => ilbm(data)?,
            PictureKind::Svg => svg(data)?,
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

/// Pictures of the Amiga, whose screens were 8 inches wide. A dot need not be as wide as it is high.
fn ilbm(data: &[u8]) -> Option<[Length; 2]> {
    let head = data.get(20..40).filter(|_| data.get(12..16) == Some(b"BMHD"))?;
    let screen = big_word(head, 16).filter(|screen| (160..=1600).contains(screen)).unwrap_or(640);
    let dot = |count: i64| Length::from_smallest(8 * Length::PER_INCH).scaled(count, screen);
    let (x, y) = (i64::from(head[14]), i64::from(head[15]));
    let is_likely = x > 0 && y > 0 && x <= 5 * y && y <= 5 * x;
    let height = dot(big_word(head, 2)?);
    Some([dot(big_word(head, 0)?), if is_likely { height.scaled(y, x) } else { height }])
}

/// WordPerfect's graphics: their first record says it, in parts of an inch.
fn wpg(data: &[u8]) -> Option<[Length; 2]> {
    const PER_INCH: i64 = 1200;
    let start = usize::try_from(little(data, 4)?).ok()?;
    let record = data.get(start..).filter(|_| data.starts_with(b"\xffWPC"))?;
    let of = |n: i64, per: i64| {
        let per = if per == 0 { PER_INCH } else { per };
        Length::from_smallest(Length::PER_INCH).scaled(n.abs(), per)
    };
    if data.get(10) == Some(&1) {
        // After the version and flags.
        let sides = [little_word(record, 4)?, little_word(record, 6)?];
        return (record[0] == 15).then_some(sides.map(|n| of(n, PER_INCH)));
    }
    // After the length, which may need two bytes more, the units, how long its numbers are, and the corners.
    let at = if record.get(3)? == &0xff { 6 } else { 4 };
    let is_deep = record.get(at + 4)? != &0;
    let place = |n: usize| {
        if is_deep {
            little(record, at + 5 + 4 * n)
        } else {
            little_word(record, at + 5 + 2 * n).map(|n| i64::from(n as i16))
        }
    };
    let one = if is_deep { 1 << 16 } else { 1 };
    let side = |n: usize, per: i64| {
        let per = if per == 0 { PER_INCH } else { per };
        Some(of(place(n + 2)? - place(n)?, per * one))
    };
    let sides = [side(0, little_word(record, at)?)?, side(1, little_word(record, at + 2)?)?];
    (data.get(10) == Some(&2) && record[1] == 1).then_some(sides)
}

/// Whether it is a bitmap of GEM: its version, the length of its head, how many planes it has, how long the piece is that is there
/// again and again, and how wide and high it is. Those with colours have a word that says so.
fn is_gem_image(data: &[u8]) -> bool {
    let word = |at: usize| big_word(data, 2 * at).unwrap_or(0);
    let is_ximg = data.get(16..20) == Some(b"XIMG");
    (word(0) == 1 && word(1) >= 8 || is_ximg && word(0) <= 1)
        && word(1) <= 0x1000
        && matches!(word(2), 1..=8 | 16 | 24 | 32)
        && matches!(word(3), 1..=8)
        && word(6) > 0
        && word(7) > 0
}

/// A metafile of GEM says how large its page is, in tenths of millimetres, what its corners are, and on what part of it is drawn.
fn gem(data: &[u8]) -> Option<[Length; 2]> {
    let word = |at: usize| little_word(data, 2 * at).map(|n| i64::from(n as i16));
    let corners = |at: usize| Some([word(at)?, word(at + 1)?, word(at + 2)?, word(at + 3)?]);
    let (drawn, window) = (corners(4)?, corners(10)?);
    let side = |n: usize| {
        let [part, whole] = [drawn, window].map(|corners| (corners[n + 2] - corners[n]).abs());
        let page = word(8 + n)?.max(0);
        let shown = if drawn == [0; 4] { whole } else { part };
        (whole > 0).then(|| Length::new(page, Unit::per_inch(254)).scaled(shown, whole))
    };
    // Some programs only counted what is left of the middle and above it. Then what is drawn may be more.
    let is_told =
        word(0)? == -1 && (drawn == [0; 4] || drawn[0].max(drawn[2]) > 0 || drawn[1].max(drawn[3]) > 0);
    is_told.then_some([side(0)?, side(1)?])
}

/// What an SVG says in its first element.
fn svg(data: &[u8]) -> Option<[Length; 2]> {
    let start = data.windows(4).position(|four| four == b"<svg")?;
    let end = data[start..].iter().position(|&byte| byte == b'>')?;
    let element = std::str::from_utf8(&data[start..start + end]).ok()?;
    let side = |name: &str| {
        // The name of another attribute may end the same.
        let (_, rest) = element.match_indices(name).find_map(|(at, _)| {
            let rest = element[at + name.len()..].trim_start().strip_prefix('=')?.trim_start();
            element[..at].ends_with(|c: char| c.is_ascii_whitespace()).then_some((at, rest))
        })?;
        let quote = rest.chars().next().filter(|c| matches!(c, '"' | '\''))?;
        let value = rest[1..].split(quote).next()?.trim();
        let digits = value.len() - value.trim_start_matches(|c: char| c.is_ascii_digit() || c == '.').len();
        let (number, unit) = value.split_at(digits);
        let per_inch = match unit {
            "" | "px" => 96.0,
            "pt" => 72.0,
            "pc" => 6.0,
            "in" => 1.0,
            "cm" => 2.54,
            "mm" => 25.4,
            _ => return None,
        };
        let inches = number.parse::<f64>().ok()? / per_inch;
        Some(Length::from_smallest((inches * Length::PER_INCH as f64).round() as i64))
    };
    Some([side("width")?, side("height")?])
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

    #[test]
    fn kinds_of_files() {
        use PictureKind::*;
        let is = |data: &'static [u8], called: &str| PictureKind::in_file(data, called);
        assert_eq!(is(b"GIF89a", "a.png"), Some((Gif, &b"GIF89a"[..])));
        assert_eq!(is(b"\x89PNG", "a.gif"), Some((Png, &b"\x89PNG"[..])));
        assert_eq!(is(b"<?xml version='1.0'?><svg/>", "a"), Some((Svg, &b"<?xml version='1.0'?><svg/>"[..])));
        assert_eq!(is(b"<?xml version='1.0'?><html/>", "a.svg"), None);
        assert_eq!(is(b"", "a.png"), None);
        assert_eq!(is(b"abc", "image/JPEG"), Some((Jpeg, &b"abc"[..])));
        assert_eq!(is(b"abc", "image/other"), None);
        assert!(matches!(is(b"\xff\xff\x18\0\x65\0\x02\0", ""), Some((Gem, _))));
        assert_eq!(is(b"\xff\xff\x18\0\0\0\x02\0", ""), None);
        let image = b"\0\x01\0\x08\0\x01\0\x02\0\x55\0\x55\0\x10\0\x01";
        assert!(matches!(is(image, ""), Some((GemImage, _))));
        assert_eq!(is(&image[..14], ""), None);
        assert_eq!(is(b"\0\x01\0\0\0\x0a\0\x02\0\x55\0\x55\0\x10\0\x01", "a.ttf"), None);
    }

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
        // WordPerfect's: 2400 by 1200 parts of 1/1200 inch, and in version 2 of 1/100 inch from -50 to 150.
        let head = |version: u8| [&b"\xffWPC\x10\0\0\0\x01\x16"[..], &[version, 0, 0, 0, 0, 0]].concat();
        let first = [&head(1)[..], &[15, 6, 1, 0, 0x60, 9, 0xb0, 4]].concat();
        let mut amiga = b"FORM\0\0\0\x20ILBMBMHD\0\0\0\x14".to_vec();
        amiga.extend([1, 64, 0, 100, 0, 0, 0, 0, 2, 0, 0, 0, 0, 0, 10, 11, 1, 64, 0, 200]);
        assert_eq!(size(PictureKind::Ilbm, &amiga), points(576, 198));
        assert_eq!(PictureKind::in_file(&amiga, ""), Some((PictureKind::Ilbm, &amiga[..])));
        assert_eq!(size(PictureKind::Wpg, &first), points(144, 72));
        let words = |words: &[i16]| words.iter().flat_map(|n| n.to_le_bytes()).collect::<Vec<_>>();
        let place = [&words(&[100, 100])[..], &[0], &words(&[-50, 0, 150, 100])].concat();
        for length in [&[23][..], &[0xff, 23, 0]] {
            let second = [&head(2)[..], &[4, 1, 0], length, &place].concat();
            assert_eq!(size(PictureKind::Wpg, &second), points(144, 72));
        }
        let svg =
            |inside: &str| size(PictureKind::Svg, format!("<?xml?>\n<svg {inside}><g/></svg>").as_bytes());
        assert_eq!(svg("stroke-width='3' width='72pt' height = \"96\""), points(72, 72));
        assert_eq!(svg("width='2.54cm' height='.5in'"), points(72, 36));
        assert_eq!([svg("width='100%' height='1em'"), svg("viewBox='0 0 1 1'")], [None; 2]);
        use PictureKind::*;
        // GEM's: a page of 4 by 2 inches, 8000 by 4000 units, and drawn on is the half of it.
        let head = |drawn: [i16; 4]| {
            let page = [1016, 508, -4000, 2000, 4000, -2000, 0];
            words(&[&[-1, 15, 101, 2][..], &drawn, &page].concat())
        };
        assert_eq!(size(Gem, &head([-2000, -2000, 2000, 0])), points(144, 72));
        assert_eq!(size(Gem, &head([0; 4])), points(288, 144));
        assert_eq!(size(Gem, &head([-2000, -2000, -9, 0])), None);
        // And 100 by 50 dots of 254 and 508 thousandths of a millimetre.
        let image = [1, 8, 1, 2, 254, 508, 100, 50].map(u16::to_be_bytes).concat();
        assert_eq!(size(GemImage, &image), points(72, 72));
        for kind in [Png, Jpeg, Gif, Emf, Dib, Pict, Tiff, Wpg, Gem, GemImage, Svg] {
            for end in 0..40 {
                size(kind, &[0xff; 40][..end]);
                size(kind, &jpeg[..end.min(jpeg.len())]);
                size(kind, &png[..end]);
            }
        }
    }
}
