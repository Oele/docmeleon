//! Pictures that are in the file: each in a stream, with what it is and how large before it.

use docmeleon_core::{Budget, Error};
use docmeleon_text::PictureKind;
use miniz_oxide::inflate::decompress_to_vec_zlib_with_limit;

use crate::bytes::{Bytes, long_at, word_at};

/// What the picture is, and its file.
type Found = (PictureKind, Vec<u8>);

/// How many bytes of a Windows bitmap are before the size of its colours.
const FILE_HEADER: usize = 14;
/// How many bytes the older form has before the picture.
const OLD_HEAD: usize = 44;

/// Finds the picture in a stream. None if it is a drawing of StarOffice's own, which no document has.
pub(crate) fn find(stream: &[u8], budget: &mut Budget) -> Result<Option<Found>, Error> {
    let Some(data) = inside(stream) else { return Ok(None) };
    budget.memory(data.len())?;
    budget.work(data.len())?;
    match data {
        [b'B', b'M', ..] => bitmap(data, budget),
        _ => Ok(kind(data).map(|(kind, from)| (kind, data[from..].to_vec()))),
    }
}

/// What kind of picture begins here, and after how many bytes a document wants it.
pub(crate) fn kind(data: &[u8]) -> Option<(PictureKind, usize)> {
    const PLACEABLE: &[u8] = &[0xd7, 0xcd, 0xc6, 0x9a];
    const PLACEABLE_HEADER: usize = 22;
    Some(match data {
        [b'G', b'I', b'F', b'8', ..] => (PictureKind::Gif, 0),
        [0x89, b'P', b'N', b'G', ..] => (PictureKind::Png, 0),
        [0xff, 0xd8, 0xff, ..] => (PictureKind::Jpeg, 0),
        [b'I', b'I', 42, 0, ..] | [b'M', b'M', 0, 42, ..] => (PictureKind::Tiff, 0),
        [1 | 2, 0, 9, 0, 0, 1 | 3, ..] => (PictureKind::Wmf, 0),
        [1, 0, 0, 0, ..] if data.get(40..44) == Some(b" EMF") => (PictureKind::Emf, 0),
        _ if data.starts_with(PLACEABLE) && data.len() > PLACEABLE_HEADER => {
            (PictureKind::Wmf, PLACEABLE_HEADER)
        }
        _ => return None,
    })
}

/// What stands behind the head of a stream.
fn inside(stream: &[u8]) -> Option<&[u8]> {
    const NEW: &[u8] = b"GRF5";
    const NATIVE: &[u8] = b"NAT5";
    let Some(new) = stream.strip_prefix(NEW) else { return stream.get(OLD_HEAD..) };
    let mut bytes = Bytes(new);
    // Three records of a version and a length: this one, how it is measured, and in some the file as it was.
    bytes.word()?;
    let head = bytes.long()? as usize;
    // The second one is within the first.
    let data = bytes.0.get(head..)?;
    let Some(native) = data.strip_prefix(NATIVE) else { return Some(data) };
    let mut bytes = Bytes(native);
    for _ in 0..2 {
        bytes.word()?;
        let len = bytes.long()? as usize;
        if len > 0 {
            let mut own = Bytes(bytes.0);
            own.word()?;
            let size = own.long()? as usize;
            bytes.take(len)?;
            return bytes.0.get(..size).or(Some(bytes.0));
        }
    }
    None
}

/// A bitmap of Windows, without the header of its file. StarOffice 5 packs them in a way of its own.
fn bitmap(data: &[u8], budget: &mut Budget) -> Result<Option<Found>, Error> {
    const HEADER: usize = 40;
    /// "SD" and a number, where other bitmaps say how they are packed.
    const PACKED: u32 = 0x0100_4453;
    const START: usize = FILE_HEADER + HEADER;
    let Some(dib) = data.get(FILE_HEADER..) else { return Ok(None) };
    if long_at(data, FILE_HEADER) != Some(HEADER as u32) || long_at(dib, 16) != Some(PACKED) {
        // The stream has room behind it at times.
        let size = long_at(data, 2).map_or(0, |size| size as usize).checked_sub(FILE_HEADER);
        let whole = size.filter(|&size| size > HEADER).and_then(|size| dib.get(..size)).unwrap_or(dib);
        return Ok(Some((PictureKind::Dib, whole.to_vec())));
    }
    let [Some(packed), Some(size), Some(packing)] = [0, 4, 8].map(|at| long_at(data, START + at)) else {
        return Ok(None);
    };
    let size = size as usize;
    budget.memory(size.saturating_add(HEADER))?;
    let from = START + 12;
    let to = from.saturating_add(packed as usize).min(data.len());
    let Some(inner) =
        data.get(from..to).and_then(|packed| decompress_to_vec_zlib_with_limit(packed, size).ok())
    else {
        return Ok(None);
    };
    budget.work(inner.len())?;
    let mut out = dib[..HEADER].to_vec();
    out[16..20].copy_from_slice(&packing.to_le_bytes());
    // The colours are packed too, and count as part of the dots.
    let bits = word_at(dib, 14).unwrap_or(0);
    let said = long_at(dib, 32).unwrap_or(0) as usize;
    let colors = if bits <= 8 && said == 0 { 4 << bits } else { 4 * said.min(256) };
    out[20..24].copy_from_slice(&(inner.len().saturating_sub(colors) as u32).to_le_bytes());
    out.extend(inner);
    Ok(Some((PictureKind::Dib, out)))
}

#[cfg(test)]
mod tests {
    use docmeleon_core::Limits;
    use miniz_oxide::deflate::compress_to_vec_zlib;

    use super::*;

    #[test]
    fn a_packed_bitmap_is_unpacked() {
        let mut data = b"BM".to_vec();
        data.resize(FILE_HEADER, 0);
        data.extend([40, 0, 0, 0, 1, 0, 0, 0, 1, 0, 0, 0, 1, 0, 24, 0, b'S', b'D', 0, 1]);
        data.resize(FILE_HEADER + 40, 0);
        let packed = compress_to_vec_zlib(&[1, 2, 3, 0], 6);
        for n in [packed.len() as u32, 4, 0] {
            data.extend(n.to_le_bytes());
        }
        data.extend(packed);
        let mut budget = Budget::new(&Limits::default());
        let (kind, dib) = bitmap(&data, &mut budget).unwrap().unwrap();
        assert_eq!((kind, dib.len()), (PictureKind::Dib, 44));
        assert_eq!((&dib[16..24], &dib[40..]), (&[0, 0, 0, 0, 4, 0, 0, 0][..], &[1, 2, 3, 0][..]));
    }
}
