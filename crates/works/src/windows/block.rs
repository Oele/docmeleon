//! What everything in these files is said with: a block of numbered values.

use docmeleon_core::{Budget, Error};

use crate::little::{long, word};

/// A value.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Value {
    /// Yes or no.
    Flag(bool),
    /// A number. Of one that is a byte and a byte of rubbish it is the first.
    Number(u32),
    /// Four letters and a number, for a part of the file.
    Part([u8; 4], u32),
    /// Bytes: values in a block of their own, a list of them, or something else.
    Bytes(Vec<u8>),
}

/// Values, each with the number that says what it is of. A number that is not there means what is usual, or what is said elsewhere.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct Block {
    values: Vec<(u8, Value)>,
}

/// There is one value for each number at most.
const MOST: usize = 256;

impl Block {
    /// The block at the start of these bytes, which says itself how long it is; whether all of it could be read; and its length.
    pub(crate) fn parse(data: &[u8], budget: &mut Budget) -> Result<(Block, bool, usize), Error> {
        let Some(len) = long(data, 0).map(|len| len as usize).filter(|len| (4..=data.len()).contains(len))
        else {
            return Ok((Block::default(), false, data.len()));
        };
        let mut block = Block::default();
        let is_whole = block.fill(&data[4..len], budget)?;
        Ok((block, is_whole, len))
    }

    fn fill(&mut self, data: &[u8], budget: &mut Budget) -> Result<bool, Error> {
        let mut rest = data;
        while let [number, kind, after @ ..] = rest {
            if self.values.len() == MOST {
                return Ok(false);
            }
            budget.memory(size_of::<(u8, Value)>())?;
            // The lowest half of the kind says which numbers are signed and the like, but for these.
            let (value, len) = match kind >> 4 {
                0 => (Some(Value::Flag(kind & 8 != 0)), 0),
                1 if kind & 8 == 0 => (after.first().map(|&byte| Value::Number(byte.into())), 2),
                1 => (word(after, 0).map(|n| Value::Number(n.into())), 2),
                2 if kind & 15 == 10 => {
                    let name = after.first_chunk().copied();
                    (name.zip(long(after, 4)).map(|(name, number)| Value::Part(name, number)), 8)
                }
                2 => (long(after, 0).map(Value::Number), 4),
                8 => {
                    // The length has its own four bytes in it.
                    let len = long(after, 0).unwrap_or(0) as usize;
                    let Some(bytes) = after.get(4..len) else { return Ok(false) };
                    budget.memory(bytes.len())?;
                    (Some(Value::Bytes(bytes.to_vec())), len)
                }
                _ => return Ok(false),
            };
            let (Some(value), Some(after)) = (value, after.get(len..)) else { return Ok(false) };
            self.values.push((*number, value));
            rest = after;
        }
        Ok(rest.is_empty())
    }

    /// All of it, in the order of the file.
    pub fn iter(&self) -> impl Iterator<Item = (u8, &Value)> {
        self.values.iter().map(|(number, value)| (*number, value))
    }

    /// The value with a number.
    pub fn get(&self, number: u8) -> Option<&Value> {
        self.values.iter().find(|value| value.0 == number).map(|value| &value.1)
    }

    /// The same, if it is yes or no.
    pub fn flag(&self, number: u8) -> Option<bool> {
        match self.get(number)? {
            Value::Flag(flag) => Some(*flag),
            _ => None,
        }
    }

    /// The same, if it is a number.
    pub fn number(&self, number: u8) -> Option<u32> {
        match self.get(number)? {
            Value::Number(n) => Some(*n),
            _ => None,
        }
    }

    /// The same, if it is bytes.
    pub fn bytes(&self, number: u8) -> Option<&[u8]> {
        match self.get(number)? {
            Value::Bytes(bytes) => Some(bytes),
            _ => None,
        }
    }

    /// The values in bytes, and whether all of them could be read. There are none if there are no bytes.
    pub(crate) fn inner(&self, number: u8, budget: &mut Budget) -> Result<(Block, bool), Error> {
        let mut inner = Block::default();
        let is_whole = inner.fill(self.bytes(number).unwrap_or_default(), budget)?;
        Ok((inner, is_whole))
    }

    /// Numbers that are not said here are as in the one before, in lists that say only what is new.
    pub(crate) fn after(mut self, before: &Block, budget: &mut Budget) -> Result<Block, Error> {
        budget.work(self.values.len() * before.values.len())?;
        for (number, value) in &before.values {
            if matches!(value, Value::Number(_)) && self.get(*number).is_none() {
                budget.memory(size_of::<(u8, Value)>())?;
                self.values.push((*number, value.clone()));
            }
        }
        Ok(self)
    }
}

#[cfg(test)]
mod tests {
    use docmeleon_core::Limits;

    use super::*;

    #[test]
    fn values() {
        let mut budget = Budget::new(&Limits::default());
        let inner = [0, 0x18, 7, 1, 8, 0x20, 1, 0, 0, 0];
        let mut data =
            vec![0, 0, 0, 0, 2, 0x0a, 3, 0x02, 4, 0x12, 1, 0xcc, 5, 0x1a, 1, 0xcc, 6, 0x22, 1, 2, 3, 4];
        data.extend(b"\x07\x2aPICT\x05\0\0\0\x08\x8a\x0e\0\0\0");
        data.extend(inner);
        data[0] = data.len() as u8;
        data.push(9);
        let (block, is_whole, len) = Block::parse(&data, &mut budget).unwrap();
        assert!(is_whole);
        assert_eq!(len, data.len() - 1);
        assert_eq!((block.flag(2), block.flag(3), block.flag(4)), (Some(true), Some(false), None));
        assert_eq!([4, 5, 6, 7].map(|n| block.number(n)), [Some(1), Some(0xcc01), Some(0x0403_0201), None]);
        assert_eq!(block.get(7), Some(&Value::Part(*b"PICT", 5)));
        let (inner, is_whole) = block.inner(8, &mut budget).unwrap();
        assert_eq!((inner.number(0), inner.number(8), is_whole), (Some(0x107), Some(1), true));
        // Whatever is cut off, what came before it is there.
        for len in 4..data.len() - 1 {
            data[0] = len as u8;
            let (cut, _, _) = Block::parse(&data[..len], &mut budget).unwrap();
            assert!(cut.iter().zip(block.iter()).all(|(a, b)| a == b));
        }
        let (none, is_whole, _) = Block::parse(&[9, 0, 0, 0, 2, 0x0a], &mut budget).unwrap();
        assert_eq!((none, is_whole), (Block::default(), false));
    }
}
