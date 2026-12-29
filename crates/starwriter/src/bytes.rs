//! Numbers and words that stand in a row, and the records that files are made of.
//!
//! A record is a letter or a code, its length in three bytes, with these four counted, and what is in it. That may be records again.

/// What is still to be read of something.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Bytes<'a>(pub(crate) &'a [u8]);

impl<'a> Bytes<'a> {
    pub(crate) fn take(&mut self, n: usize) -> Option<&'a [u8]> {
        let (taken, rest) = self.0.split_at_checked(n)?;
        self.0 = rest;
        Some(taken)
    }

    pub(crate) fn byte(&mut self) -> Option<u8> {
        self.take(1).map(|bytes| bytes[0])
    }

    pub(crate) fn word(&mut self) -> Option<u16> {
        self.take(2).map(|bytes| u16::from_le_bytes([bytes[0], bytes[1]]))
    }

    /// A word that may be negative.
    pub(crate) fn short(&mut self) -> Option<i64> {
        self.word().map(|word| i64::from(word as i16))
    }

    pub(crate) fn long(&mut self) -> Option<u32> {
        self.take(4).map(|bytes| u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
    }

    /// A long word that may be negative.
    pub(crate) fn int(&mut self) -> Option<i64> {
        self.long().map(|long| i64::from(long as i32))
    }

    /// Words with their length before them.
    pub(crate) fn words(&mut self) -> Option<&'a [u8]> {
        let mut rest = *self;
        let n = rest.word()?;
        let words = rest.take(n.into())?;
        *self = rest;
        Some(words)
    }
}

/// The word at a place.
pub(crate) fn word_at(data: &[u8], at: usize) -> Option<u16> {
    Bytes(data.get(at..)?).word()
}

/// The long word at a place.
pub(crate) fn long_at(data: &[u8], at: usize) -> Option<u32> {
    Bytes(data.get(at..)?).long()
}

/// A record.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Record<'a> {
    /// The letter or the code that says what it is.
    pub(crate) kind: u8,
    pub(crate) body: &'a [u8],
}

/// What a record has that begins with a byte that says how much of it is of a fixed length.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Split<'a> {
    pub(crate) flags: u8,
    pub(crate) fixed: Bytes<'a>,
    pub(crate) rest: Bytes<'a>,
}

impl<'a> Record<'a> {
    pub(crate) fn split(&self) -> Option<Split<'a>> {
        let (&flags, rest) = self.body.split_first()?;
        let (fixed, rest) = rest.split_at_checked(usize::from(flags & 15))?;
        Some(Split { flags, fixed: Bytes(fixed), rest: Bytes(rest) })
    }
}

/// Records after each other.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Records<'a> {
    pub(crate) rest: &'a [u8],
    /// One of them is longer than what there is.
    pub(crate) is_cut: bool,
}

impl<'a> Records<'a> {
    pub(crate) fn new(data: &'a [u8]) -> Records<'a> {
        Records { rest: data, is_cut: false }
    }

    /// Whether something is wrong with them, once all have been taken.
    pub(crate) fn is_broken(&self) -> bool {
        self.is_cut || !self.rest.is_empty()
    }
}

impl<'a> Iterator for Records<'a> {
    type Item = Record<'a>;

    fn next(&mut self) -> Option<Record<'a>> {
        let head = long_at(self.rest, 0)?;
        let (kind, len) = (head as u8, (head >> 8) as usize);
        if len < 4 {
            return None;
        }
        self.is_cut |= len > self.rest.len();
        let (own, rest) = self.rest.split_at(len.min(self.rest.len()));
        self.rest = rest;
        Some(Record { kind, body: &own[4..] })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn records_that_are_cut_are_told() {
        let mut records = Records::new(b"A\x06\0\0abB\x09\0\0c");
        assert_eq!(records.next().map(|record| (record.kind, record.body)), Some((b'A', &b"ab"[..])));
        assert_eq!(records.next().map(|record| (record.kind, record.body)), Some((b'B', &b"c"[..])));
        assert_eq!(records.next(), None);
        assert!(records.is_broken());
    }
}
