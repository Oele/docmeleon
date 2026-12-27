//! Pictures as files: their kinds, what a file has before them that a document has not, and how large they are by themselves.

use docmeleon_core::{Length, Unit};
use docmeleon_text::PictureKind;

/// The ends of the names of parts with pictures.
const NAMES: [(PictureKind, &str); 10] = [
    (PictureKind::Png, "png"),
    (PictureKind::Jpeg, "jpg"),
    (PictureKind::Pict, "pct"),
    (PictureKind::Wmf, "wmf"),
    (PictureKind::Emf, "emf"),
    (PictureKind::Dib, "bmp"),
    (PictureKind::Wpg, "wpg"),
    (PictureKind::Gif, "gif"),
    (PictureKind::Tiff, "tif"),
    (PictureKind::Svg, "svg"),
];

/// What a file has before a picture of QuickDraw.
const PICT_HEAD: usize = 512;
/// How a Windows metafile starts that says its size, and how long that head is.
const PLACEABLE: [u8; 4] = [0xd7, 0xcd, 0xc6, 0x9a];
const PLACEABLE_HEAD: usize = 22;
/// How long the head of a bitmap's file is.
const BITMAP_HEAD: usize = 14;
/// Dots to the inch where a picture does not say how many.
const USUAL_DOTS: i64 = 96;

/// The end of the name of a part with such a picture; none for a kind that is not known here.
pub(crate) fn name(kind: PictureKind) -> Option<&'static str> {
    NAMES.iter().find(|(known, _)| *known == kind).map(|(_, name)| *name)
}

/// The picture in a file, and its kind: by its first bytes, or else by what it is called.
pub(crate) fn from_file<'d>(data: &'d [u8], called: &str) -> Option<(PictureKind, &'d [u8])> {
    let kind = match data {
        [0x89, b'P', b'N', b'G', ..] => PictureKind::Png,
        [0xff, 0xd8, 0xff, ..] => PictureKind::Jpeg,
        [0xd7, 0xcd, 0xc6, 0x9a, ..] | [1 | 2, 0, 9, 0, 0, 1 | 3, ..] => PictureKind::Wmf,
        [1, 0, 0, 0, ..] if data.get(40..44) == Some(b" EMF") => PictureKind::Emf,
        [b'B', b'M', ..] if data.len() > BITMAP_HEAD + 12 => PictureKind::Dib,
        [0xff, b'W', b'P', b'C', ..] => PictureKind::Wpg,
        [b'G', b'I', b'F', b'8', ..] => PictureKind::Gif,
        [b'I', b'I', 42, 0, ..] | [b'M', b'M', 0, 42, ..] => PictureKind::Tiff,
        _ if data.starts_with(b"<?xml") || data.starts_with(b"<svg") => {
            let start = &data[..data.len().min(1000)];
            return start.windows(4).any(|four| four == b"<svg").then_some((PictureKind::Svg, data));
        }
        _ if data.is_empty() => return None,
        _ => {
            let end = called.rsplit(['.', '/', '-']).next().unwrap_or_default().to_ascii_lowercase();
            let end = match &end[..] {
                "jpeg" => "jpg",
                "pict" => "pct",
                "tiff" => "tif",
                end => end,
            };
            NAMES.iter().find(|(_, name)| *name == end)?.0
        }
    };
    let head = match kind {
        PictureKind::Pict if data.len() > PICT_HEAD && data[..PICT_HEAD].iter().all(|&b| b == 0) => PICT_HEAD,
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

/// The bytes of a file with a picture that is shown so large.
pub(crate) fn to_file(kind: PictureKind, data: &[u8], shown: (Length, Length)) -> Vec<u8> {
    let mut file = Vec::with_capacity(data.len() + PICT_HEAD);
    match kind {
        PictureKind::Pict => file.extend([0; PICT_HEAD]),
        PictureKind::Wmf => {
            let side = |length: Length| length.in_units(Unit::TWIP).clamp(1, 0x7fff) as u16;
            file.extend(PLACEABLE);
            // A number that means nothing, the corners in twips, how many of these go in an inch, and nothing again.
            let words = [0, 0, 0, side(shown.0), side(shown.1), 1440, 0, 0];
            file.extend(words.iter().flat_map(|word: &u16| word.to_le_bytes()));
            let sum = file.as_chunks::<2>().0.iter().fold(0, |sum, word| sum ^ u16::from_le_bytes(*word));
            file.extend(sum.to_le_bytes());
        }
        PictureKind::Dib => {
            let bits = (BITMAP_HEAD + bits_at(data).min(data.len())) as u32;
            file.extend(b"BM");
            file.extend(((BITMAP_HEAD + data.len()) as u32).to_le_bytes());
            file.extend([0; 4]);
            file.extend(bits.to_le_bytes());
        }
        _ => {}
    }
    file.extend(data);
    file
}

fn little(data: &[u8], at: usize) -> Option<i64> {
    let bytes = data.get(at..at + 4)?;
    Some(i32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]).into())
}

fn little_word(data: &[u8], at: usize) -> Option<i64> {
    data.get(at..at + 2).map(|bytes| u16::from_le_bytes([bytes[0], bytes[1]]).into())
}

fn big_word(data: &[u8], at: usize) -> Option<i64> {
    data.get(at..at + 2).map(|bytes| u16::from_be_bytes([bytes[0], bytes[1]]).into())
}

/// Where the dots of a bitmap start: after its head and its colours.
fn bits_at(data: &[u8]) -> usize {
    let head = little(data, 0).unwrap_or(0).clamp(0, 1 << 16) as usize;
    if head < 40 {
        // The kind of OS/2, with colours of three bytes.
        let depth = little_word(data, 10).unwrap_or(0);
        return head + if depth <= 8 { 3 << depth } else { 0 };
    }
    let depth = little_word(data, 14).unwrap_or(0);
    let used = little(data, 32).unwrap_or(0).clamp(0, 1 << 16) as usize;
    let colors = if used == 0 && depth <= 8 { 1 << depth } else { used };
    // Three masks where the colours are packed in another way than usual.
    let masks = if little(data, 16) == Some(3) && head == 40 { 12 } else { 0 };
    head + masks + colors * 4
}

/// How large a picture is by itself, as programs take it: by its dots if it does not say more.
pub(crate) fn natural_size(kind: PictureKind, data: &[u8]) -> Option<(Length, Length)> {
    let dots = |n: i64, per_inch: i64| Length::from_smallest(Length::PER_INCH).scaled(n, per_inch.max(1));
    let (width, height) = match kind {
        PictureKind::Png => png_size(data)?,
        PictureKind::Jpeg => jpeg_size(data)?,
        PictureKind::Gif => {
            (dots(little_word(data, 6)?, USUAL_DOTS), dots(little_word(data, 8)?, USUAL_DOTS))
        }
        PictureKind::Emf => {
            // Its frame, in hundredths of a millimetre.
            let side = |from: usize| Some(little(data, from + 8)? - little(data, from)?);
            let length = |n: i64| Length::from_smallest(n.saturating_mul(360));
            (length(side(24)?), length(side(28)?))
        }
        PictureKind::Pict => {
            let side = |from: usize| Some(big_word(data, from + 4)? - big_word(data, from)?);
            (dots(side(4)?, 72), dots(side(2)?, 72))
        }
        PictureKind::Dib => {
            let (width, height) = match little(data, 0)? {
                12 => (little_word(data, 4)?, little_word(data, 6)?),
                _ => (little(data, 4)?, little(data, 8)?.abs()),
            };
            let per_inch = |at: usize| {
                let per_metre = little(data, at).filter(|_| little(data, 0) >= Some(40)).unwrap_or(0);
                if per_metre > 0 { (per_metre * 254 + 5000) / 10_000 } else { USUAL_DOTS }
            };
            (dots(width, per_inch(24)), dots(height, per_inch(28)))
        }
        _ => return None,
    };
    (width > Length::ZERO && height > Length::ZERO).then_some((width, height))
}

fn png_size(data: &[u8]) -> Option<(Length, Length)> {
    let number = |at: usize| Some(big_word(data, at)? << 16 | big_word(data, at + 2)?);
    let (width, height) = (number(16)?, number(20)?);
    let inch = Length::from_smallest(Length::PER_INCH);
    let mut at = 8;
    // Its chunks, until the one with the dots.
    while let (Some(size), Some(name)) = (number(at), data.get(at + 4..at + 8)) {
        if name == b"pHYs" && data.get(at + 16) == Some(&1) {
            let side = |n: i64, per_metre: i64| inch.scaled(n * 10_000, (per_metre * 254).max(1));
            return Some((side(width, number(at + 8)?), side(height, number(at + 12)?)));
        }
        if name == b"IDAT" {
            break;
        }
        at += size as usize + 12;
    }
    Some((inch.scaled(width, USUAL_DOTS), inch.scaled(height, USUAL_DOTS)))
}

fn jpeg_size(data: &[u8]) -> Option<(Length, Length)> {
    let inch = Length::from_smallest(Length::PER_INCH);
    let (mut at, mut per_inch) = (2, None);
    loop {
        let marker = *data.get(at + 1).filter(|_| data[at] == 0xff)?;
        if marker == 0xff {
            at += 1;
            continue;
        }
        let part = data.get(at + 4..)?;
        match marker {
            0xe0 if part.starts_with(b"JFIF\0") => {
                let dots = |at: usize| big_word(part, at).filter(|n| *n > 0);
                per_inch = match part.get(7)? {
                    1 => dots(8).zip(dots(10)).map(|(x, y)| (x * 100, y * 100)),
                    2 => dots(8).zip(dots(10)).map(|(x, y)| (x * 254, y * 254)),
                    _ => None,
                };
            }
            0xc0..=0xcf if !matches!(marker, 0xc4 | 0xc8 | 0xcc) => {
                let (height, width) = (big_word(part, 1)?, big_word(part, 3)?);
                let (x, y) = per_inch.unwrap_or((USUAL_DOTS * 100, USUAL_DOTS * 100));
                return Some((inch.scaled(width * 100, x), inch.scaled(height * 100, y)));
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
    fn files_and_what_is_in_them() {
        use PictureKind::*;
        let shown = (Length::points(72), Length::points(36));
        for kind in [Png, Jpeg, Pict, Wmf, Emf, Dib, Wpg, Gif, Tiff, Svg] {
            for data in [&b"any bytes, as long as they are no picture"[..], &[7; 600]] {
                let file = to_file(kind, data, shown);
                let called = format!("Pictures/1.{}", name(kind).unwrap());
                assert_eq!(from_file(&file, &called), Some((kind, data)), "{kind:?}");
            }
        }
        assert_eq!(from_file(b"GIF89a", "a.png"), Some((Gif, &b"GIF89a"[..])));
        assert_eq!(
            from_file(b"<?xml version='1.0'?><svg/>", "a"),
            Some((Svg, &b"<?xml version='1.0'?><svg/>"[..]))
        );
        assert_eq!(from_file(b"<?xml version='1.0'?><html/>", "a.svg"), None);
        assert_eq!(from_file(b"", "a.png"), None);
        assert_eq!(from_file(b"\x89PNG", "a.gif"), Some((Png, &b"\x89PNG"[..])));
    }

    #[test]
    fn sizes() {
        let mut png = b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR\0\0\0\x60\0\0\0\x30\x08\0\0\0\0crc.".to_vec();
        let inch = Length::points(72);
        assert_eq!(natural_size(PictureKind::Png, &png), Some((inch, Length::points(36))));
        png.extend(b"\0\0\0\x09pHYs\0\0\x0e\xc4\0\0\x0e\xc4\x01crc.");
        let (width, _) = natural_size(PictureKind::Png, &png).unwrap();
        assert!((width - inch).smallest().abs() < 1000);
        let jpeg = b"\xff\xd8\xff\xe0\0\x10JFIF\0\x01\x01\x01\0\x90\0\x48\0\0\xff\xc0\0\x0b\x08\0\x48\0\x90\x01\x01\x11\0";
        assert_eq!(natural_size(PictureKind::Jpeg, jpeg), Some((inch, inch)));
        assert_eq!(
            natural_size(PictureKind::Pict, &[0, 0, 0, 0, 0, 0, 0, 36, 0, 72]),
            Some((inch, Length::points(36)))
        );
        for kind in
            [PictureKind::Png, PictureKind::Jpeg, PictureKind::Emf, PictureKind::Dib, PictureKind::Pict]
        {
            for end in 0..40 {
                natural_size(kind, &[0xff; 40][..end]);
                natural_size(kind, &jpeg[..end.min(jpeg.len())]);
                natural_size(kind, &png[..end]);
            }
        }
    }
}
