//! The wrappers in which files of a classic Macintosh travelled: MacBinary I, II and III, AppleSingle, and BinHex 4.0. A file there
//! has two parts, of which programs for documents keep the document in the first one, the data fork.
//!
//! AppleDouble keeps that part in a file of its own, so that there is nothing to take off.

use std::borrow::Cow;

use docmeleon_core::{Budget, Error};

/// The data fork of a file that was in a wrapper.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DataFork<'a> {
    /// Its bytes.
    pub data: Cow<'a, [u8]>,
    /// Whether all of it is there, and its checksum right, if there is one.
    pub is_whole: bool,
}

/// Takes the wrapper off, if there is one.
pub fn unwrap<'a>(data: &'a [u8], budget: &mut Budget) -> Result<Option<DataFork<'a>>, Error> {
    match mac_binary(data).or_else(|| apple_single(data)) {
        Some(fork) => Ok(Some(fork)),
        None => bin_hex(data, budget),
    }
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

fn mac_binary(data: &[u8]) -> Option<DataFork<'_>> {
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
    (is_new || is_first()).then(|| fork(data, start, len))
}

fn apple_single(data: &[u8]) -> Option<DataFork<'_>> {
    const MARK: [u8; 4] = [0, 5, 0x16, 0];
    const HEAD: usize = 26;
    const DATA_FORK: usize = 1;
    if !data.starts_with(&MARK) {
        return None;
    }
    let mut parts = (0..word(data, 24)?).map(|part| HEAD + 12 * part);
    let part = parts.find(|&at| long(data, at) == Some(DATA_FORK))?;
    Some(fork(data, long(data, part + 4)?, long(data, part + 8)?))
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

fn bin_hex<'a>(data: &[u8], budget: &mut Budget) -> Result<Option<DataFork<'a>>, Error> {
    /// The words before it, after which the version follows.
    const NOTICE: &[u8] = b"(This file must be converted with BinHex";
    /// A letter can stand before those.
    const FARTHEST: usize = 0x1_0000;
    /// What comes after the name: a version, type and creator, flags, and the lengths of both parts.
    const REST_OF_HEAD: usize = 1 + 4 + 4 + 2 + 4 + 4;
    let near = &data[..data.len().min(FARTHEST)];
    let Some(at) = near.windows(NOTICE.len()).position(|part| part == NOTICE) else { return Ok(None) };
    let is_line_end = |byte: &u8| matches!(byte, b'\r' | b'\n');
    let mut rest = &data[at..];
    let text = loop {
        let Some(end) = rest.iter().position(is_line_end) else { return Ok(None) };
        rest = &rest[end + 1..];
        if let [b':', text @ ..] = rest {
            break text;
        }
    };
    budget.work(text.len())?;
    let mut bytes = BinHex { text: text.iter(), bits: 0, bit_count: 0, last: 0, more: 0 };
    let name_len = usize::from(bytes.next().unwrap_or(0));
    let mut head = vec![name_len as u8];
    head.extend(bytes.by_ref().take(name_len + REST_OF_HEAD));
    let Some(len) = long(&head, 1 + name_len + REST_OF_HEAD - 8) else { return Ok(None) };
    let mut sum = || Some(u16::from_be_bytes([bytes.next()?, bytes.next()?]));
    if sum() != Some(crc16(0, &head)) {
        return Ok(None);
    }
    // One character less than two for a byte that comes back 255 times: no more than this can come.
    let len_here = len.min(text.len().saturating_mul(255));
    let mut data = Vec::new();
    while data.len() < len_here {
        const STEP: usize = 0x4000;
        let step = STEP.min(len_here - data.len());
        budget.memory(step)?;
        budget.work(step)?;
        let before = data.len();
        data.extend(bytes.by_ref().take(step));
        if data.len() < before + step {
            break;
        }
    }
    let mut sum = || Some(u16::from_be_bytes([bytes.next()?, bytes.next()?]));
    let is_whole = data.len() == len && sum() == Some(crc16(0, &data));
    Ok(Some(DataFork { data: Cow::Owned(data), is_whole }))
}

#[cfg(test)]
mod tests {
    use docmeleon_core::Limits;

    use super::*;

    fn taken(data: &[u8]) -> Option<(Vec<u8>, bool)> {
        let fork = unwrap(data, &mut Budget::new(&Limits::default())).unwrap()?;
        Some((fork.data.into_owned(), fork.is_whole))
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
        let end = letter.len() - 12;
        assert!(taken(&letter.as_bytes()[..end]).is_some_and(|(_, is_whole)| !is_whole));
        for len in 0..letter.len() {
            taken(&letter.as_bytes()[..len]);
        }
        assert_eq!(taken(&letter.as_bytes()[..80]), None);
        assert_eq!(taken(b"(This file must be converted with BinHex 4.0)"), None);
    }
}
