//! Pictures in the text ([MS-DOC] 2.9.190 to 2.9.193, [MS-ODRAW] 2.2.9 to 2.2.31).

use docmeleon_core::{Error, How, Length, Unit, What, divide};
use docmeleon_text::{PictureKind, PlacedPicture, Sides};
use miniz_oxide::deflate::compress_to_vec_zlib;

use super::Writer;

/// What a side is that nothing says anything of.
const USUAL: Length = Length::points(72);
/// No side may be longer, or shorter, in twips.
const LONGEST: i64 = 31_680;
const SHORTEST: i64 = 15;
/// The first shape of the main text would have this number.
const FIRST_SHAPE: u32 = 1025;

/// How a kind of picture is kept: the kind of its record, what that says of itself, and the number of the kind.
fn record_of(kind: PictureKind) -> Option<(u16, u16, u8)> {
    Some(match kind {
        PictureKind::Emf => (0xf01a, 0x3d4, 2),
        PictureKind::Wmf => (0xf01b, 0x216, 3),
        PictureKind::Pict => (0xf01c, 0x542, 4),
        PictureKind::Jpeg => (0xf01d, 0x46a, 5),
        PictureKind::Png => (0xf01e, 0x6e0, 6),
        PictureKind::Dib => (0xf01f, 0x7a8, 7),
        PictureKind::Tiff => (0xf029, 0x6e4, 0x11),
        _ => return None,
    })
}

/// A record of a drawing. `head` is its version and what it says of itself.
fn record(head: u16, kind: u16, data: &[u8]) -> Vec<u8> {
    let len = data.len() as u32;
    [&head.to_le_bytes()[..], &kind.to_le_bytes(), &len.to_le_bytes(), data].concat()
}

impl Writer<'_> {
    /// Puts a picture in the stream with the data. Where it is there; none if a file cannot have it.
    pub(super) fn picture(&mut self, placed: &PlacedPicture) -> Result<Option<u32>, Error> {
        let picture = self.document.pictures.get(placed.picture.0 as usize);
        let Some((picture, (kind, says, number))) =
            picture.and_then(|picture| Some((picture, record_of(picture.kind)?)))
        else {
            self.lose(What::Picture, How::Dropped);
            return Ok(None);
        };
        self.budget.work(picture.data.len())?;
        // The bytes stand here three times before they are in the file.
        self.budget.memory(picture.data.len().saturating_mul(4) + 1024)?;
        let sides = match (placed.width, placed.height) {
            (Some(width), Some(height)) => [width, height],
            (one, other) => {
                self.lose(What::Picture, How::Approximated);
                [one.or(other).unwrap_or(USUAL), other.or(one).unwrap_or(USUAL)]
            }
        };
        let in_twips = sides.map(|side| side.in_units(Unit::TWIP));
        if in_twips.iter().any(|side| !(SHORTEST..=LONGEST).contains(side)) {
            self.lose(What::Picture, How::Approximated);
        }
        let [width, height] = in_twips.map(|side| side.clamp(SHORTEST, LONGEST) as u16);

        let id = digest(&picture.data);
        let mut blip = id.to_vec();
        if matches!(picture.kind, PictureKind::Emf | PictureKind::Wmf | PictureKind::Pict) {
            // How large it is, unpacked and on paper, and packed.
            let packed = compress_to_vec_zlib(&picture.data, 6);
            blip.extend((picture.data.len() as u32).to_le_bytes());
            let [width, height] = [width, height].map(i32::from);
            for n in [0, 0, width, height, width * 635, height * 635] {
                blip.extend(n.to_le_bytes());
            }
            blip.extend((packed.len() as u32).to_le_bytes());
            blip.extend([0, 0xfe]);
            blip.extend(packed);
        } else {
            blip.push(0xff);
            blip.extend(&picture.data[..]);
        }
        let blip = record(says << 4, kind, &blip);
        let mut store = vec![number, number];
        store.extend(id);
        store.extend([0xff, 0]);
        for n in [blip.len() as u32, 1, 0, 0] {
            store.extend(n.to_le_bytes());
        }
        store.extend(blip);
        let store = record(u16::from(number) << 4 | 2, 0xf007, &store);

        self.shapes += 1;
        let mut shape = record(75 << 4 | 2, 0xf00a, &{
            let mut own = (FIRST_SHAPE + self.shapes).to_le_bytes().to_vec();
            own.extend(0x0a00_u32.to_le_bytes());
            own
        });
        shape.extend(self.looks(placed, sides));
        shape.extend(record(0, 0xf010, &0x8000_0000_u32.to_le_bytes()));
        let shape = record(15, 0xf004, &shape);

        let at = self.data.len() as u32;
        let len = 68 + shape.len() + store.len();
        let data = &mut self.data;
        data.extend((len as u32).to_le_bytes());
        for word in [68, 0x64] {
            data.extend(u16::to_le_bytes(word));
        }
        data.extend([0; 20]);
        for word in [width, height, 1000, 1000] {
            data.extend(word.to_le_bytes());
        }
        data.extend([0; 32]);
        data.extend(shape);
        data.extend(store);
        Ok(Some(at))
    }

    /// What the shape of a picture says: which one it is, what is cut off, and what one hears who cannot see it.
    fn looks(&mut self, placed: &PlacedPicture, [width, height]: [Length; 2]) -> Vec<u8> {
        let Sides { top, right, bottom, left } = placed.crop;
        // What is cut off at each side is a part of all of it.
        let part = |cut: Length, shown: Length, ends: [Length; 2]| {
            let whole = shown + ends[0] + ends[1];
            if whole <= Length::ZERO {
                return 0;
            }
            let part = divide(i128::from(cut.smallest()) * 65_536, i128::from(whole.smallest()));
            part.clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32
        };
        let mut all: Vec<(u16, u32)> = Vec::new();
        for (id, cut, shown, ends) in [
            (0x0100, top, height, [top, bottom]),
            (0x0101, bottom, height, [top, bottom]),
            (0x0102, left, width, [left, right]),
            (0x0103, right, width, [left, right]),
        ] {
            let part = part(cut, shown, ends);
            if part != 0 {
                all.push((id, part as u32));
            }
        }
        // The picture is the one that comes behind the shape.
        all.push((0x4104, 1));
        // No line around it.
        all.push((0x01ff, 0x0008_0000));
        let mut long = Vec::new();
        if let Some(text) = placed.description.as_ref().filter(|text| !text.is_empty()) {
            let units = text.encode_utf16().take(1000).chain([0]);
            long.extend(units.flat_map(u16::to_le_bytes));
            all.push((0x8381, long.len() as u32));
        }
        let mut out = Vec::new();
        for (id, value) in &all {
            out.extend(id.to_le_bytes());
            out.extend(value.to_le_bytes());
        }
        out.extend(long);
        record((all.len() as u16) << 4 | 3, 0xf00b, &out)
    }
}

/// The number by which programs know a picture: its MD4 digest (RFC 1320).
fn digest(data: &[u8]) -> [u8; 16] {
    let mut state: [u32; 4] = [0x6745_2301, 0xefcd_ab89, 0x98ba_dcfe, 0x1032_5476];
    let mut block = |bytes: &[u8; 64]| {
        let mut words = [0_u32; 16];
        for (word, own) in words.iter_mut().zip(bytes.as_chunks().0) {
            *word = u32::from_le_bytes(*own);
        }
        let [mut a, mut b, mut c, mut d] = state;
        for step in 0..48 {
            let (round, k) = (step / 16, step % 16);
            let (mixed, at, more) = match round {
                0 => (b & c | !b & d, k, 0),
                1 => (b & c | b & d | c & d, k % 4 * 4 + k / 4, 0x5a82_7999),
                _ => (b ^ c ^ d, [0, 8, 4, 12, 2, 10, 6, 14, 1, 9, 5, 13, 3, 11, 7, 15][k], 0x6ed9_eba1),
            };
            let turn = [[3, 7, 11, 19], [3, 5, 9, 13], [3, 9, 11, 15]][round][k % 4];
            let sum = a.wrapping_add(mixed).wrapping_add(words[at]).wrapping_add(more);
            (a, d, c, b) = (d, c, b, sum.rotate_left(turn));
        }
        for (own, new) in state.iter_mut().zip([a, b, c, d]) {
            *own = own.wrapping_add(new);
        }
    };
    let (blocks, rest) = data.as_chunks();
    let mut last = rest.to_vec();
    blocks.iter().for_each(&mut block);
    last.push(0x80);
    last.resize((last.len() + 8).next_multiple_of(64) - 8, 0);
    last.extend((data.len() as u64 * 8).to_le_bytes());
    last.as_chunks().0.iter().for_each(&mut block);
    let mut out = [0; 16];
    for (out, own) in out.as_chunks_mut().0.iter_mut().zip(state) {
        *out = own.to_le_bytes();
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn digests() {
        // The first and the last of the examples of the RFC.
        let hex = |data: &[u8]| digest(data).map(|byte| format!("{byte:02x}")).concat();
        assert_eq!(hex(b""), "31d6cfe0d16ae931b73c59d7e0c089c0");
        assert_eq!(hex(&b"1234567890".repeat(8)), "e33b4ddc9c38f2199c3e7b164fcc0536");
    }
}
