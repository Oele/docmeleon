//! The wrappers in which files of a classic Macintosh travelled: MacBinary I, II and III, AppleSingle, and BinHex 4.0. A file there
//! has two parts, of which programs for documents keep the document in the first one, the data fork.
//!
//! AppleDouble keeps that part in a file of its own, so that there is nothing to take off.

use std::borrow::Cow;

use docmeleon_core::{Budget, Error};

/// A part of a file that was in a wrapper: mostly the data fork.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DataFork<'a> {
    /// Its bytes.
    pub data: Cow<'a, [u8]>,
    /// Whether all of it is there, and its checksum right, if there is one.
    pub is_whole: bool,
}

/// A file that was in a wrapper, with all that a Macintosh knows of it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MacFile<'a> {
    /// What kind of file it is, and which program made it: four letters each.
    pub types: Types,
    /// The first part.
    pub data: DataFork<'a>,
    /// The other part, which has the [resources](crate::mac_resources).
    pub resources: DataFork<'a>,
}

/// What kind of file one is, and which program made it.
pub type Types = [[u8; 4]; 2];

/// Takes the wrapper off, if there is one.
pub fn unwrap<'a>(data: &'a [u8], budget: &mut Budget) -> Result<Option<DataFork<'a>>, Error> {
    match mac_binary(data).or_else(|| apple_single(data)) {
        Some(file) => Ok(Some(file.data)),
        None => Ok(bin_hex(data, budget, false)?.map(|file| file.data)),
    }
}

/// Takes the wrapper off, if there is one, and gives all that was in it.
pub fn file<'a>(data: &'a [u8], budget: &mut Budget) -> Result<Option<MacFile<'a>>, Error> {
    match mac_binary(data).or_else(|| apple_single(data)) {
        Some(file) => Ok(Some(file)),
        None => bin_hex(data, budget, true),
    }
}

/// What kind of file is in the wrapper, if there is one.
pub fn types(data: &[u8]) -> Option<Types> {
    let file = mac_binary(data).or_else(|| apple_single(data));
    file.map(|file| file.types).or_else(|| Some(HexHead::new(data)?.types))
}

fn types_at(data: &[u8], at: usize) -> Types {
    let of = |at: usize| data.get(at..).and_then(<[u8]>::first_chunk).copied().unwrap_or_default();
    [of(at), of(at + 4)]
}

fn word(data: &[u8], at: usize) -> Option<usize> {
    Some(u16::from_be_bytes(data.get(at..at.checked_add(2)?)?.try_into().ok()?).into())
}

fn long(data: &[u8], at: usize) -> Option<usize> {
    u32::from_be_bytes(data.get(at..at.checked_add(4)?)?.try_into().ok()?).try_into().ok()
}

/// So many bytes from a place on, or as many as there are.
fn fork(data: &[u8], start: usize, len: usize) -> DataFork<'_> {
    let rest = data.get(start..).unwrap_or_default();
    let is_whole = len <= rest.len();
    DataFork { data: Cow::Borrowed(&rest[..len.min(rest.len())]), is_whole }
}

/// The checksum of MacBinary and of BinHex: CRC-16 with the polynomial 0x1021, from zero on.
fn crc16(crc: u16, bytes: &[u8]) -> u16 {
    bytes.iter().fold(crc, |crc, &byte| {
        (0..8).fold(
            crc ^ u16::from(byte) << 8,
            |crc, _| {
                if crc & 0x8000 != 0 { crc << 1 ^ 0x1021 } else { crc << 1 }
            },
        )
    })
}

fn mac_binary(data: &[u8]) -> Option<MacFile<'_>> {
    /// The head, and what each part is filled up to.
    const BLOCK: usize = 128;
    const LONGEST: usize = 0x7f_ffff;
    let head = data.get(..BLOCK)?;
    let name = head.get(2..2 + usize::from(head[1]))?;
    let [len, len_of_other] = [long(head, 83)?, long(head, 87)?];
    let start = BLOCK + word(head, 120)?.next_multiple_of(BLOCK);
    if head[0] != 0 || head[74] != 0 || !(1..=63).contains(&name.len()) {
        return None;
    }
    // Version III says that it is one, and II has a checksum. Of the first one only what is not there can tell.
    let is_new = head[102..106] == *b"mBIN" || word(head, 124) == Some(crc16(0, &head[..124]).into());
    let is_first = || {
        head[82] == 0
            && head[101..].iter().all(|&byte| byte == 0)
            && name.iter().all(|&letter| letter >= b' ')
            && len.max(len_of_other) <= LONGEST
            && BLOCK + len.next_multiple_of(BLOCK) + len_of_other <= data.len().next_multiple_of(BLOCK)
    };
    (is_new || is_first()).then(|| MacFile {
        types: types_at(head, 65),
        data: fork(data, start, len),
        resources: fork(data, start.saturating_add(len.next_multiple_of(BLOCK)), len_of_other),
    })
}

fn apple_single(data: &[u8]) -> Option<MacFile<'_>> {
    const MARK: [u8; 4] = [0, 5, 0x16, 0];
    const HEAD: usize = 26;
    const DATA_FORK: usize = 1;
    const RESOURCE_FORK: usize = 2;
    const FINDER_INFO: usize = 9;
    if !data.starts_with(&MARK) {
        return None;
    }
    let count = word(data, 24)?;
    let part = |kind: usize| {
        let at = (0..count).map(|part| HEAD + 12 * part).find(|&at| long(data, at) == Some(kind))?;
        Some(fork(data, long(data, at + 4)?, long(data, at + 8)?))
    };
    let nothing = DataFork { data: Cow::Borrowed(&[]), is_whole: true };
    Some(MacFile {
        types: part(FINDER_INFO).map_or_else(Types::default, |info| types_at(&info.data, 0)),
        data: part(DATA_FORK)?,
        resources: part(RESOURCE_FORK).unwrap_or(nothing),
    })
}

/// The bytes that the characters of a BinHex file stand for.
struct BinHex<'a> {
    text: std::slice::Iter<'a, u8>,
    bits: u32,
    bit_count: u32,
    /// The last byte, and how many times it comes once more.
    last: u8,
    more: u8,
}

impl BinHex<'_> {
    const REPEAT: u8 = 0x90;

    /// The next byte, before repeated ones are put back.
    fn packed(&mut self) -> Option<u8> {
        const LETTERS: &[u8; 64] = b"!\"#$%&'()*+,-012345689@ABCDEFGHIJKLMNPQRSTUVXYZ[`abcdefhijklmpqr";
        const VALUES: [u8; 256] = {
            let mut values = [0xff; 256];
            let mut value = 0;
            while value < LETTERS.len() {
                values[LETTERS[value] as usize] = value as u8;
                value += 1;
            }
            values
        };
        while self.bit_count < 8 {
            let letter = *self.text.find(|letter| !letter.is_ascii_whitespace())?;
            let value = VALUES[usize::from(letter)];
            if value == 0xff {
                // The end, or something that does not belong here.
                self.text = [].iter();
                return None;
            }
            self.bits = self.bits << 6 | u32::from(value);
            self.bit_count += 6;
        }
        self.bit_count -= 8;
        Some((self.bits >> self.bit_count) as u8)
    }
}

impl Iterator for BinHex<'_> {
    type Item = u8;

    fn next(&mut self) -> Option<u8> {
        while self.more == 0 {
            let byte = self.packed()?;
            // How many times the byte before it stands there, which counts that one too. Zero is the sign itself.
            let count = if byte == Self::REPEAT { self.packed()? } else { 0 };
            if count == 0 {
                self.last = byte;
                return Some(byte);
            }
            self.more = count - 1;
        }
        self.more -= 1;
        Some(self.last)
    }
}

/// The start of a BinHex file.
struct HexHead<'a> {
    types: Types,
    /// How long both parts are.
    lens: [usize; 2],
    /// What comes after it.
    rest: BinHex<'a>,
}

impl HexHead<'_> {
    fn new(data: &[u8]) -> Option<HexHead<'_>> {
        /// The words before it, after which the version follows.
        const NOTICE: &[u8] = b"(This file must be converted with BinHex";
        /// A letter can stand before those.
        const FARTHEST: usize = 0x1_0000;
        /// What comes after the name: a version, type and creator, flags, and the lengths of both parts.
        const REST_OF_HEAD: usize = 1 + 4 + 4 + 2 + 4 + 4;
        let near = &data[..data.len().min(FARTHEST)];
        let at = near.windows(NOTICE.len()).position(|part| part == NOTICE)?;
        let is_line_end = |byte: &u8| matches!(byte, b'\r' | b'\n');
        let mut rest = &data[at..];
        let text = loop {
            let end = rest.iter().position(is_line_end)?;
            rest = &rest[end + 1..];
            if let [b':', text @ ..] = rest {
                break text;
            }
        };
        let mut rest = BinHex { text: text.iter(), bits: 0, bit_count: 0, last: 0, more: 0 };
        let name_len = usize::from(rest.next().unwrap_or(0));
        let mut head = vec![name_len as u8];
        head.extend(rest.by_ref().take(name_len + REST_OF_HEAD));
        let at = 1 + name_len + 1;
        let lens = [long(&head, at + 10)?, long(&head, at + 14)?];
        (rest.checksum() == Some(crc16(0, &head))).then(|| HexHead { types: types_at(&head, at), lens, rest })
    }
}

impl BinHex<'_> {
    /// The checksum that comes after each part.
    fn checksum(&mut self) -> Option<u16> {
        Some(u16::from_be_bytes([self.next()?, self.next()?]))
    }

    /// The next part, and its checksum.
    fn part<'a>(&mut self, len: usize, budget: &mut Budget) -> Result<DataFork<'a>, Error> {
        // One character less than two for a byte that comes back 255 times: no more than this can come.
        let len_here = len.min(self.text.len().saturating_add(2).saturating_mul(255));
        let mut data = Vec::new();
        while data.len() < len_here {
            const STEP: usize = 0x4000;
            let step = STEP.min(len_here - data.len());
            budget.memory(step)?;
            budget.work(step)?;
            let before = data.len();
            data.extend(self.by_ref().take(step));
            if data.len() < before + step {
                break;
            }
        }
        let is_whole = data.len() == len && self.checksum() == Some(crc16(0, &data));
        Ok(DataFork { data: Cow::Owned(data), is_whole })
    }
}

/// The second part is empty if it is not asked for.
fn bin_hex<'a>(data: &[u8], budget: &mut Budget, has_both: bool) -> Result<Option<MacFile<'a>>, Error> {
    let Some(HexHead { types, lens: [len, len_of_other], mut rest }) = HexHead::new(data) else {
        return Ok(None);
    };
    budget.work(rest.text.len())?;
    let data = rest.part(len, budget)?;
    let resources = if has_both {
        rest.part(len_of_other, budget)?
    } else {
        DataFork { data: Cow::Owned(Vec::new()), is_whole: true }
    };
    Ok(Some(MacFile { types, data, resources }))
}

#[cfg(test)]
mod tests {
    use docmeleon_core::Limits;

    use super::*;

    fn taken(data: &[u8]) -> Option<(Vec<u8>, bool)> {
        let fork = unwrap(data, &mut Budget::new(&Limits::default())).unwrap()?;
        Some((fork.data.into_owned(), fork.is_whole))
    }

    /// The kind and the program, and both parts, of which each is whole.
    fn all(data: &[u8]) -> Option<([Vec<u8>; 3], [bool; 2])> {
        let file = file(data, &mut Budget::new(&Limits::default())).unwrap()?;
        assert_eq!(types(data), Some(file.types));
        let parts = [file.types.concat(), file.data.data.into_owned(), file.resources.data.into_owned()];
        Some((parts, [file.data.is_whole, file.resources.is_whole]))
    }

    fn parts(texts: [&str; 3]) -> [Vec<u8>; 3] {
        texts.map(|text| text.as_bytes().to_vec())
    }

    /// A file of MacBinary I with these parts.
    fn wrapped(data: &[u8], other: &[u8]) -> Vec<u8> {
        let mut all = vec![0; 128];
        (all[1], all[2]) = (1, b'a');
        all[65..73].copy_from_slice(b"WORDMACA");
        all[83..87].copy_from_slice(&(data.len() as u32).to_be_bytes());
        all[87..91].copy_from_slice(&(other.len() as u32).to_be_bytes());
        for part in [data, other] {
            all.extend(part);
            all.resize(all.len().next_multiple_of(128), 0);
        }
        all
    }

    #[test]
    fn the_three_versions_of_macbinary() {
        let first = wrapped(b"text", b"other");
        assert_eq!(taken(&first), Some((b"text".to_vec(), true)));
        assert_eq!(all(&first), Some((parts(["WORDMACA", "text", "other"]), [true; 2])));
        // The checksum tells the second one, whose head may have flags where the first one has nothing.
        let mut second = first.clone();
        (second[101], second[122], second[123]) = (1, 129, 129);
        assert_eq!(taken(&second), None);
        let sum = crc16(0, &second[..124]);
        second[124..126].copy_from_slice(&sum.to_be_bytes());
        assert_eq!(taken(&second), Some((b"text".to_vec(), true)));
        // There can be a head behind the head.
        second[120..122].copy_from_slice(&3_u16.to_be_bytes());
        let sum = crc16(0, &second[..124]);
        second[124..126].copy_from_slice(&sum.to_be_bytes());
        second.splice(128..128, [7; 128]);
        assert_eq!(taken(&second), Some((b"text".to_vec(), true)));
        let mut third = first.clone();
        third[101] = 1;
        third[102..106].copy_from_slice(b"mBIN");
        assert_eq!(taken(&third), Some((b"text".to_vec(), true)));
        // One that stops too early, and what is none.
        assert_eq!(taken(&third[..130]), Some((b"te".to_vec(), false)));
        assert_eq!(all(&third[..259]), Some((parts(["WORDMACA", "text", "oth"]), [true, false])));
        assert_eq!(taken(&first[..130]), None);
        let mut no_name = first;
        no_name[1] = 0;
        assert_eq!(taken(&no_name), None);
    }

    #[test]
    fn one_file_of_apple() {
        let mut data = vec![0, 5, 0x16, 0, 0, 2, 0, 0];
        data.resize(24, 0);
        data.extend([0, 2]);
        for part in [[9, 50, 2], [1, 52, 4]] {
            data.extend(part.iter().flat_map(|number: &u32| number.to_be_bytes()));
        }
        data.extend(b"..text");
        assert_eq!(taken(&data), Some((b"text".to_vec(), true)));
        assert_eq!(taken(&data[..54]), Some((b"te".to_vec(), false)));
        assert_eq!(taken(&data[..30]), None);
        assert_eq!(
            all(&data),
            Some((["\0".repeat(8), "text".into(), String::new()].map(Into::into), [true; 2]))
        );
        // With the kind and the other part.
        let mut data = data[..24].to_vec();
        data.extend([0, 3]);
        for part in [[2, 62, 5], [9, 67, 32], [1, 99, 4]] {
            data.extend(part.iter().flat_map(|number: &u32| number.to_be_bytes()));
        }
        data.extend(b"otherTEXTttxt");
        data.resize(99, 0);
        data.extend(b"text");
        assert_eq!(all(&data), Some((parts(["TEXTttxt", "text", "other"]), [true; 2])));
    }

    /// Bytes as the characters of BinHex, with nothing repeated.
    fn in_letters(bytes: &[u8]) -> String {
        const LETTERS: &[u8] = b"!\"#$%&'()*+,-012345689@ABCDEFGHIJKLMNPQRSTUVXYZ[`abcdefhijklmpqr";
        let (mut bits, mut count, mut out) = (0_u32, 0, String::new());
        for &byte in bytes.iter().chain(&[0, 0]) {
            (bits, count) = (bits << 8 | u32::from(byte), count + 8);
            while count >= 6 {
                count -= 6;
                out.push(LETTERS[(bits >> count & 63) as usize].into());
                if out.len() % 65 == 64 {
                    out.push('\r');
                }
            }
        }
        out
    }

    #[test]
    fn letters_of_binhex() {
        let mut head = b"\x01a\0TEXTttxt\0\0".to_vec();
        head.extend([0, 0, 0, 9, 0, 0, 0, 0]);
        head.extend(crc16(0, &head).to_be_bytes());
        // Seven times an e, and the sign that says so, which is there itself.
        let sum = crc16(0, b"eeeeeee\x90!").to_be_bytes();
        // The zeros of the head may stand as they are; those behind the sum are the other part.
        let packed = [&head[..], b"e\x90\x07\x90\0!", &sum, &[0, 0]].concat();
        let letter = format!(
            "From: me\r\r(This file must be converted with BinHex 4.0)\r\r:{}:\r",
            in_letters(&packed)
        );
        assert_eq!(taken(letter.as_bytes()), Some((b"eeeeeee\x90!".to_vec(), true)));
        let whole = [b"TEXTttxt".to_vec(), b"eeeeeee\x90!".to_vec(), Vec::new()];
        assert_eq!(all(letter.as_bytes()), Some((whole, [true; 2])));
        let end = letter.len() - 12;
        assert!(taken(&letter.as_bytes()[..end]).is_some_and(|(_, is_whole)| !is_whole));
        for len in 0..letter.len() {
            taken(&letter.as_bytes()[..len]);
        }
        assert_eq!(taken(&letter.as_bytes()[..80]), None);
        assert_eq!(taken(b"(This file must be converted with BinHex 4.0)"), None);
    }
}
