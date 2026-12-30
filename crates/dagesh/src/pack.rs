//! Files that are packed. That is done as Lempel, Ziv and Welch described it, with codes that all have 13 bits.

use docmeleon_core::{Budget, Error};

const BITS: u32 = 13;
/// The code that ends the text.
const END: usize = (1 << BITS) - 1;
/// The first code that is not a byte.
const FIRST: usize = 256;

/// The text that was packed, and whether its end was there.
pub(crate) fn unpack(data: &[u8], budget: &mut Budget) -> Result<(Vec<u8>, bool), Error> {
    let mut out: Vec<u8> = Vec::new();
    // Each code that is not a byte stands for a piece of the text before it: where that begins, and how long it is.
    let mut pieces: Vec<(usize, usize)> = Vec::new();
    // What the code before stood for.
    let mut before: Option<(usize, usize)> = None;
    let mut bits = 0u32;
    let mut count = 0;
    budget.work(data.len())?;
    budget.memory(END * size_of::<(usize, usize)>())?;
    for &byte in data {
        bits = bits << 8 | u32::from(byte);
        count += 8;
        if count < BITS {
            continue;
        }
        count -= BITS;
        let code = (bits >> count) as usize & END;
        if code == END {
            return Ok((out, true));
        }
        // The table grows by the piece before and one byte more, until all codes are used.
        if let Some((start, len)) = before
            && FIRST + pieces.len() < END
        {
            pieces.push((start, len + 1));
        }
        let start = out.len();
        let len = match code.checked_sub(FIRST) {
            None => {
                budget.memory(1)?;
                out.push(code as u8);
                1
            }
            Some(at) => {
                let Some(&(from, len)) = pieces.get(at) else { return Ok((out, false)) };
                budget.memory(len)?;
                budget.work(len)?;
                // The last byte of the newest piece may be the first that is written here.
                for at in from..from + len {
                    out.push(out[at]);
                }
                len
            }
        };
        before = Some((start, len));
    }
    Ok((out, false))
}

#[cfg(test)]
mod tests {
    use docmeleon_core::Limits;

    use super::*;

    fn packed(codes: &[usize]) -> Vec<u8> {
        let bits: String = codes.iter().map(|code| format!("{code:013b}")).collect();
        let bits = bits.as_bytes().chunks(8);
        bits.map(|byte| byte.iter().enumerate().map(|(i, bit)| (bit - b'0') << (7 - i)).sum()).collect()
    }

    fn unpacked(codes: &[usize]) -> (String, bool) {
        let (text, is_whole) = unpack(&packed(codes), &mut Budget::new(&Limits::default())).unwrap();
        (String::from_utf8(text).unwrap(), is_whole)
    }

    #[test]
    fn codes() {
        let [a, b] = (*b"ab").map(usize::from);
        assert_eq!(unpacked(&[END]), (String::new(), true));
        // 256 is "ab", 257 "ba", 258 "abb".
        assert_eq!(unpacked(&[a, b, 256, 257, 258, END, a]), ("ababbaabb".into(), true));
        // A code that is made at the moment that it is used: 256 is "aa", 257 "aaa".
        assert_eq!(unpacked(&[a, 256, 257, END]), ("aaaaaa".into(), true));
        assert_eq!(unpacked(&[a, b, 300, a]), ("ab".into(), false));
        assert_eq!(unpacked(&[a, b]), ("ab".into(), false));
    }

    #[test]
    fn a_small_file_that_becomes_large() {
        let codes: Vec<usize> = std::iter::once(65).chain(FIRST..END).chain([END - 1; 20_000]).collect();
        let limits = Limits { memory: 1 << 20, ..Limits::default() };
        assert!(matches!(unpack(&packed(&codes), &mut Budget::new(&limits)), Err(Error::Limit(_))));
    }
}
