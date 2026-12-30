//! The records of a file, and the numbers in them.

use std::borrow::Cow;

use docmeleon_core::{Budget, Error};

/// What a file begins with: the first record, which has six bytes.
const START: &[u8] = b"FFFF00000006";
/// A record begins with its key, how many bytes it has, and which one of its kind it is.
const HEAD: usize = 20;
/// The key of the record that begins a text, and of the one that ends the last.
pub(crate) const BEGIN: u16 = 0xffff;
pub(crate) const END: u16 = 0xfffe;

/// A file of Paige.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct File<'a> {
    data: Cow<'a, [u8]>,
}

/// One of the records that a file is made of.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Record<'a> {
    /// Where it begins in the file.
    pub place: usize,
    /// What it has.
    pub key: u16,
    /// Which one of its kind it is, where its text begins, or how many things are in it.
    pub element: u32,
    /// What it says.
    pub data: &'a [u8],
    /// Whether all of it is there.
    pub is_whole: bool,
}

/// What a record says.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Value<'a> {
    /// A number.
    Number(i64),
    /// Bytes, such as text.
    Bytes(&'a [u8]),
}

/// Whether the bytes are those of a file of Paige.
pub fn is_paige(data: &[u8]) -> bool {
    data.starts_with(START) && data.get(START.len()..HEAD).is_some_and(|version| hex(version).is_some())
}

/// The number that digits say, all of which have to be some.
fn hex(digits: &[u8]) -> Option<u32> {
    digits.iter().try_fold(0u32, |sum, &digit| {
        let digit = char::from(digit).to_digit(16)?;
        sum.checked_mul(16)?.checked_add(digit)
    })
}

impl<'a> File<'a> {
    /// Takes the bytes of a file.
    pub fn parse(data: &'a [u8]) -> Result<File<'a>, Error> {
        if is_paige(data) { Ok(File { data: Cow::Borrowed(data) }) } else { Err(Error::NotThisFormat) }
    }

    /// The bytes of the file.
    pub fn to_bytes(&self) -> Vec<u8> {
        self.data.to_vec()
    }

    /// The same file, with bytes of its own.
    pub fn into_owned(self) -> File<'static> {
        File { data: Cow::Owned(self.data.into_owned()) }
    }

    pub(crate) fn len(&self) -> usize {
        self.data.len()
    }

    /// Its records, up to the one that ends them, or as far as they go.
    pub fn records(&self) -> impl Iterator<Item = Record<'_>> {
        let mut next = Some(0);
        std::iter::from_fn(move || {
            let place = next.take()?;
            let head = self.data.get(place..place + HEAD)?;
            let key = hex(&head[..4])? as u16;
            let (len, element) = (hex(&head[4..12])? as usize, hex(&head[12..])?);
            let from = place + HEAD;
            let end = from.saturating_add(len);
            let data = self.data.get(from..end).unwrap_or(&self.data[from..]);
            next = (key != END).then_some(end);
            Some(Record { place, key, element, data, is_whole: data.len() == len })
        })
    }
}

impl<'a> Record<'a> {
    /// What it says, as far as that can be understood. Not every record is made of these: some have bytes of a program or a system.
    pub(crate) fn values(&self, budget: &mut Budget) -> Result<Vec<Value<'a>>, Error> {
        const MORE: usize = size_of::<Value<'_>>();
        let mut values = Vec::new();
        let mut last = 0;
        let mut rest = self.data;
        while let Some((&code, after)) = rest.split_first() {
            rest = after;
            match code {
                // Bytes, after how many there are.
                0 => {
                    let Some(len) = rest.iter().position(|&byte| byte == b',') else { break };
                    let Some(count) = hex(&rest[..len]) else { break };
                    rest = &rest[len + 1..];
                    let bytes = &rest[..rest.len().min(count as usize)];
                    rest = &rest[bytes.len()..];
                    budget.memory(MORE)?;
                    values.push(Value::Bytes(bytes));
                }
                // A short and a long number.
                1 | 2 => {
                    let is_negative = rest.first() == Some(&b'-');
                    let digits = &rest[usize::from(is_negative)..];
                    let len = digits.iter().take(8).take_while(|digit| digit.is_ascii_hexdigit()).count();
                    let number = i64::from(hex(&digits[..len]).unwrap_or(0));
                    last = if is_negative { -number } else { number };
                    rest = &digits[len..];
                    budget.memory(MORE)?;
                    values.push(Value::Number(last));
                }
                // The last number again, once or more often.
                0x81 | 0x82 => {
                    budget.memory(MORE)?;
                    values.push(Value::Number(last));
                }
                0xc1 | 0xc2 => {
                    let Some((&count, after)) = rest.split_first() else { break };
                    rest = after;
                    budget.memory(MORE * usize::from(count))?;
                    values.extend(std::iter::repeat_n(Value::Number(last), count.into()));
                }
                // The end of the record, or something else than this.
                _ => break,
            }
        }
        Ok(values)
    }
}

impl<'a> Value<'a> {
    /// The number it is, or none at all.
    pub(crate) fn number(self) -> i64 {
        if let Value::Number(number) = self { number } else { 0 }
    }

    /// The bytes it is, or none.
    pub(crate) fn bytes(self) -> &'a [u8] {
        if let Value::Bytes(bytes) = self { bytes } else { &[] }
    }
}

#[cfg(test)]
mod tests {
    use docmeleon_core::Limits;

    use super::*;

    #[test]
    fn records_and_values() {
        let says = b"\x003,abc\x01-1F\x81\x02C\xc2\x02\x03";
        let head = format!("0007{:08X}00000002", says.len());
        let start = b"FFFF000000060001001E\x0177AA\x03";
        let data = [&start[..], head.as_bytes(), says, b"FFFE0000000100000000\x03 and more"].concat();
        let file = File::parse(&data).unwrap();
        let records = file.records().collect::<Vec<_>>();
        assert_eq!(records.iter().map(|record| record.key).collect::<Vec<_>>(), [BEGIN, 7, END]);
        assert_eq!((records[0].element, records[1].element, records[1].place), (0x1001e, 2, 26));
        let mut budget = Budget::new(&Limits::default());
        let values = records[1].values(&mut budget).unwrap();
        let numbers = [-31, -31, 12, 12, 12].map(Value::Number);
        assert_eq!(values, [&[Value::Bytes(b"abc")], &numbers[..]].concat());
        assert_eq!(file.to_bytes(), data);
    }

    #[test]
    fn what_is_no_file() {
        for data in [&b""[..], b"FFFF0000000600010", b"FFFF0000FFFF0000FFFF", b"FFFF00000006000100zz"] {
            assert_eq!(File::parse(data), Err(Error::NotThisFormat));
        }
    }
}
