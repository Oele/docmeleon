//! The lists that newer versions keep: records with a number, and values in them with numbers.

use docmeleon_core::{Budget, Error};

/// The kinds of the pieces that a list is made of.
const LIST: u16 = 1;
const RECORD: u16 = 2;
const VALUE: u16 = 3;
/// The shortest head of a piece.
const HEAD: usize = 12;

/// A record of a list.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Record<'a> {
    pub(crate) number: u32,
    values: Vec<(u32, &'a [u8])>,
}

impl<'a> Record<'a> {
    /// The value with this number.
    pub(crate) fn value(&self, number: u32) -> Option<&'a [u8]> {
        self.values.iter().find(|value| value.0 == number).map(|value| value.1)
    }

    /// The same as a number.
    pub(crate) fn number(&self, number: u32) -> Option<u32> {
        self.value(number).map(be)
    }

    /// The same as text with its length before it.
    pub(crate) fn text(&self, number: u32) -> &'a [u8] {
        self.value(number).map(pascal).unwrap_or_default()
    }
}

/// A number of up to four bytes, the highest first.
pub(crate) fn be(bytes: &[u8]) -> u32 {
    bytes.iter().take(4).fold(0, |number, &byte| number << 8 | u32::from(byte))
}

/// Text with its length before it, as much as there is.
pub(crate) fn pascal(bytes: &[u8]) -> &[u8] {
    let (&len, rest) = bytes.split_first().unwrap_or((&0, &[]));
    &rest[..rest.len().min(len.into())]
}

/// The records of a list, as far as it goes.
pub(crate) fn records<'a>(data: &'a [u8], budget: &mut Budget) -> Result<Vec<Record<'a>>, Error> {
    let mut records: Vec<Record<'a>> = Vec::new();
    let mut rest = data;
    while let Some(piece) = rest.first_chunk::<HEAD>() {
        budget.work(1)?;
        let word = |at: usize| u16::from_be_bytes([piece[at], piece[at + 1]]);
        let head = usize::from(word(2));
        let (len, number) = (be(&piece[4..8]) as usize, be(&piece[8..12]));
        let Some(after) = rest.get(head..).filter(|_| head >= HEAD) else { break };
        rest = after;
        match word(0) {
            LIST => {}
            RECORD => {
                budget.memory(size_of::<Record<'_>>())?;
                records.push(Record { number, values: Vec::new() });
            }
            VALUE => {
                let (Some(value), Some(record)) = (rest.get(..len), records.last_mut()) else { break };
                budget.memory(2 * size_of::<(u32, &[u8])>())?;
                record.values.push((number, value));
                // At least a byte stands after each value, up to an even place.
                rest = rest.get((len + 2) / 2 * 2..).unwrap_or_default();
            }
            _ => break,
        }
    }
    Ok(records)
}

#[cfg(test)]
mod tests {
    use docmeleon_core::Limits;

    use super::*;

    #[test]
    fn records_and_values() {
        let mut data = vec![0, 1, 0, 16, 0, 0, 0, 0, 0x7f, 0xff, 0xfe, 0xdf, 0, 0, 0, 16];
        data.extend([0, 2, 0, 16, 0, 0, 0, 48, 0, 0, 0, 5, 0, 0, 0, 1]);
        data.extend([0, 3, 0, 12, 0, 0, 0, 3, 0, 0, 0, 2, 2, b'a', b'b', 0]);
        data.extend([0, 3, 0, 12, 0, 0, 0, 2, 0, 0, 0, 3, 1, 4, 0, 0]);
        data.extend([0, 2, 0, 16, 0, 0, 0, 16, 0, 0, 0, 6, 0, 0, 0, 1]);
        let mut budget = Budget::new(&Limits::default());
        let all = records(&data, &mut budget).unwrap();
        assert_eq!(all.iter().map(|record| record.number).collect::<Vec<_>>(), [5, 6]);
        assert_eq!((all[0].text(2), all[0].number(3), all[0].number(4)), (&b"ab"[..], Some(260), None));
        // One that is cut off ends with the last whole value.
        let all = records(&data[..57], &mut budget).unwrap();
        assert_eq!((all.len(), all[0].text(2), all[0].value(3)), (1, &b"ab"[..], None));
    }
}
