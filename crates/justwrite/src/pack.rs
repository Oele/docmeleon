//! The two ways in which blocks are packed.

use docmeleon_core::{Budget, Error};

/// In runs: this byte, a number and the byte that is there so many times. With the number 0 it is only itself.
const RUN: u8 = 0xee;
/// With strings, after Lempel, Ziv and Welch: codes for the letters, one to begin anew, one that is not used, and the strings.
const ANEW: u16 = 256;
const FIRST: usize = 258;
/// How many bits a code has at first, and at most.
const LEAST_BITS: u32 = 9;
const MOST_BITS: u32 = 13;

/// Unpacks runs, up to so many bytes.
pub(crate) fn runs(packed: &[u8], len: usize, budget: &mut Budget) -> Result<Vec<u8>, Error> {
    budget.work(packed.len())?;
    let mut out = Vec::new();
    let mut bytes = packed.iter().copied();
    while out.len() < len
        && let Some(byte) = bytes.next()
    {
        let (byte, times) = match byte {
            RUN => {
                // Seven bits in each byte, the lowest first; the highest bit says that there are more.
                let (mut times, mut shift) = (0usize, 0);
                for part in bytes.by_ref() {
                    times |= usize::from(part & 0x7f).checked_shl(shift).unwrap_or(0);
                    shift += 7;
                    if part & 0x80 == 0 {
                        break;
                    }
                }
                match times {
                    0 => (RUN, 1),
                    _ => match bytes.next() {
                        Some(byte) => (byte, times.min(len - out.len())),
                        None => break,
                    },
                }
            }
            _ => (byte, 1),
        };
        budget.memory(times)?;
        out.resize(out.len() + times, byte);
    }
    Ok(out)
}

/// Unpacks strings, up to so many bytes. When the table is full it begins anew by itself.
pub(crate) fn strings(packed: &[u8], len: usize, budget: &mut Budget) -> Result<Vec<u8>, Error> {
    budget.work(packed.len())?;
    let mut out: Vec<u8> = Vec::new();
    // Where each string begins in what is unpacked, and how long it is.
    let mut table: Vec<(usize, usize)> = Vec::new();
    let mut last: Option<(usize, usize)> = None;
    let (mut bits, mut held, mut count) = (0u32, 0u32, LEAST_BITS);
    let mut bytes = packed.iter();
    while out.len() < len {
        while held < count {
            let Some(&byte) = bytes.next() else { return Ok(out) };
            bits = bits << 8 | u32::from(byte);
            held += 8;
        }
        held -= count;
        let code = (bits >> held) as u16;
        bits &= (1 << held) - 1;
        if code == ANEW {
            table.clear();
            (last, count) = (None, LEAST_BITS);
            continue;
        }
        // The string that is new now is the last one and the first letter of this one, which stand there after each other.
        if let Some((start, len)) = last {
            table.push((start, len + 1));
        }
        let start = out.len();
        let (from, size) = match (u8::try_from(code), usize::from(code).checked_sub(FIRST)) {
            (Ok(letter), _) => {
                out.push(letter);
                (start, 1)
            }
            (_, Some(at)) if at < table.len() => table[at],
            _ => return Ok(out),
        };
        budget.memory(size)?;
        if code >= ANEW {
            // It may go on into itself.
            for at in from..from + size {
                out.push(out[at]);
            }
        }
        last = Some((start, size));
        let entries = FIRST + table.len();
        if entries >= 1 << MOST_BITS {
            table.clear();
            (last, count) = (None, LEAST_BITS);
        } else if entries >= 1 << count {
            count += 1;
        }
    }
    out.truncate(len);
    Ok(out)
}

#[cfg(test)]
mod tests {
    use docmeleon_core::Limits;

    use super::*;

    fn budget() -> Budget {
        Budget::new(&Limits::default())
    }

    #[test]
    fn runs_and_single_bytes() {
        let unpack = |packed: &[u8], len| runs(packed, len, &mut budget()).unwrap();
        assert_eq!(unpack(b"a\xee\x03b\xee\x00c", 9), b"abbb\xeec");
        let long = unpack(b"\xee\x80\x02x", 256);
        assert_eq!((long.len(), long[255]), (256, b'x'));
        assert_eq!(unpack(b"\xee\xff\xff\xff\xff\xff\xff\xff\xff\xff\xff\x7fx", 3), b"xxx");
        assert_eq!(unpack(b"ab\xee", 9), b"ab\xee");
        assert_eq!(unpack(b"ab\xee\x05", 9), b"ab");
    }

    /// Packs with a table, as the program does.
    fn pack(data: &[u8]) -> Vec<u8> {
        let mut out = Vec::new();
        let (mut bits, mut held) = (0u64, 0);
        let mut table: Vec<Vec<u8>> = Vec::new();
        let mut count = LEAST_BITS;
        let mut at = 0;
        let mut last: Option<Vec<u8>> = None;
        while at < data.len() {
            // What the other side knows when it reads the code: all strings but the one that this code ends.
            let known = |string: &[u8]| match string {
                [letter] => Some(u64::from(*letter)),
                _ => table.iter().position(|one| one == string).map(|at| (FIRST + at) as u64),
            };
            let mut size = 1;
            while at + size < data.len() && known(&data[at..=at + size]).is_some() {
                size += 1;
            }
            let string = &data[at..at + size];
            bits = bits << count | known(string).unwrap();
            held += count;
            while held >= 8 {
                held -= 8;
                out.push((bits >> held) as u8);
                bits &= (1 << held) - 1;
            }
            if let Some(mut last) = last.take() {
                last.push(string[0]);
                table.push(last);
            }
            last = Some(string.to_vec());
            at += size;
            let entries = FIRST + table.len();
            if entries >= 1 << MOST_BITS {
                table.clear();
                (last, count) = (None, LEAST_BITS);
            } else if entries >= 1 << count {
                count += 1;
            }
        }
        out.push((bits << (8 - held)) as u8);
        out
    }

    #[test]
    fn strings_there_and_back() {
        let mut number = 1u32;
        let mut some = |most: u32| {
            number = number.wrapping_mul(1_103_515_245).wrapping_add(12_345);
            (number >> 16) % most
        };
        let short: Vec<u8> = b"to be or not to be".repeat(9);
        let long: Vec<u8> = (0..60_000).map(|_| b'a' + some(6) as u8).collect();
        for data in [&b""[..], b"a", &short, &long] {
            let packed = pack(data);
            assert_eq!(strings(&packed, data.len(), &mut budget()).unwrap(), data);
        }
    }

    #[test]
    fn a_string_that_is_only_just_new() {
        // The letter a, and then the string that begins with it.
        let packed = (97u32 << 23 | 258 << 14).to_be_bytes();
        assert_eq!(strings(&packed, 3, &mut budget()).unwrap(), b"aaa");
        // One that begins anew, and one that is not there.
        let packed = (256u32 << 23 | 98 << 14 | 300 << 5).to_be_bytes();
        assert_eq!(strings(&packed, 9, &mut budget()).unwrap(), b"b");
    }
}
