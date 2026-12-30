//! Numbers in bytes, the lowest byte first. What is not there is 0: a damaged file is read as far as it goes.

/// The byte at a place.
pub(crate) fn byte(data: &[u8], at: usize) -> u8 {
    data.get(at).copied().unwrap_or(0)
}

fn some<const N: usize>(data: &[u8], at: usize) -> [u8; N] {
    data.get(at..).and_then(|rest| rest.first_chunk()).copied().unwrap_or([0; N])
}

/// The number of two bytes at a place.
pub(crate) fn word(data: &[u8], at: usize) -> u16 {
    u16::from_le_bytes(some(data, at))
}

/// The same, that may be below zero.
pub(crate) fn short(data: &[u8], at: usize) -> i16 {
    i16::from_le_bytes(some(data, at))
}

/// The number of four bytes at a place.
pub(crate) fn long(data: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(some(data, at))
}

/// The same, that may be below zero.
pub(crate) fn int(data: &[u8], at: usize) -> i32 {
    i32::from_le_bytes(some(data, at))
}

/// All numbers of two bytes.
pub(crate) fn words(data: &[u8]) -> impl Iterator<Item = u16> {
    data.as_chunks().0.iter().map(|&pair| u16::from_le_bytes(pair))
}

/// Goes through bytes from the first to the last.
#[derive(Clone, Debug)]
pub(crate) struct Reader<'a> {
    data: &'a [u8],
}

impl<'a> Reader<'a> {
    pub(crate) fn new(data: &'a [u8]) -> Reader<'a> {
        Reader { data }
    }

    /// The next so many bytes, if there are so many.
    pub(crate) fn take(&mut self, count: usize) -> Option<&'a [u8]> {
        let (part, rest) = self.data.split_at_checked(count)?;
        self.data = rest;
        Some(part)
    }

    pub(crate) fn word(&mut self) -> Option<u16> {
        self.take(2).map(|part| word(part, 0))
    }

    pub(crate) fn long(&mut self) -> Option<u32> {
        self.take(4).map(|part| long(part, 0))
    }

    /// What is still to come.
    pub(crate) fn rest(&self) -> &'a [u8] {
        self.data
    }
}
