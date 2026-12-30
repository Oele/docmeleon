//! Numbers and pieces of a file, one after the other.

/// A place in some bytes, from which things are read. What is not there is `None`.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Bytes<'a> {
    data: &'a [u8],
    at: usize,
}

impl<'a> Bytes<'a> {
    /// The bytes from a place on.
    pub(crate) fn at(data: &'a [u8], at: usize) -> Option<Bytes<'a>> {
        (at <= data.len()).then_some(Bytes { data, at })
    }

    pub(crate) fn place(&self) -> usize {
        self.at
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.at == self.data.len()
    }

    /// What is left.
    pub(crate) fn rest(&self) -> &'a [u8] {
        &self.data[self.at..]
    }

    pub(crate) fn take(&mut self, len: usize) -> Option<&'a [u8]> {
        let bytes = self.data.get(self.at..self.at.checked_add(len)?)?;
        self.at += len;
        Some(bytes)
    }

    pub(crate) fn byte(&mut self) -> Option<u8> {
        self.take(1).map(|bytes| bytes[0])
    }

    pub(crate) fn word(&mut self) -> Option<u16> {
        self.take(2).map(|bytes| u16::from_le_bytes([bytes[0], bytes[1]]))
    }

    pub(crate) fn long(&mut self) -> Option<u32> {
        self.take(4).map(|bytes| u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
    }

    /// A long that says how many bytes follow, or where something is.
    pub(crate) fn size(&mut self) -> Option<usize> {
        self.long().and_then(|n| usize::try_from(n).ok())
    }

    /// A number that is one, two or four bytes long: its lowest bits say which.
    pub(crate) fn count(&mut self) -> Option<usize> {
        let first = *self.rest().first()?;
        if first & 1 == 0 {
            self.byte().map(|n| usize::from(n >> 1))
        } else if first & 2 == 0 {
            self.word().map(|n| usize::from(n >> 2))
        } else {
            self.size().map(|n| n >> 3)
        }
    }

    /// The name of something: the length before it is written in yet another way.
    pub(crate) fn name(&mut self) -> Option<&'a [u8]> {
        let first = *self.rest().first()?;
        let len = if first & 3 == 2 {
            usize::from(self.byte()? >> 2)
        } else if first & 7 == 5 {
            usize::from(self.word()? >> 3)
        } else {
            return None;
        };
        self.take(len)
    }

    /// As many bytes as the long before them says, to be read by themselves.
    pub(crate) fn part(&mut self) -> Option<Bytes<'a>> {
        let len = self.size()?;
        Some(Bytes { data: self.take(len)?, at: 0 })
    }
}
