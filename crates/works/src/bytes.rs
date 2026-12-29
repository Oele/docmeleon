//! Numbers in bytes, the highest byte first.

/// Bytes that are read from the start on.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Bytes<'a> {
    data: &'a [u8],
}

impl<'a> Bytes<'a> {
    pub(crate) fn new(data: &'a [u8]) -> Bytes<'a> {
        Bytes { data }
    }

    /// What was not read yet.
    pub(crate) fn rest(&self) -> &'a [u8] {
        self.data
    }

    pub(crate) fn take(&mut self, n: usize) -> Option<&'a [u8]> {
        let (taken, rest) = self.data.split_at_checked(n)?;
        self.data = rest;
        Some(taken)
    }

    fn array<const N: usize>(&mut self) -> Option<[u8; N]> {
        self.take(N)?.try_into().ok()
    }

    pub(crate) fn byte(&mut self) -> Option<u8> {
        self.array().map(|[byte]| byte)
    }

    pub(crate) fn word(&mut self) -> Option<u16> {
        self.array().map(u16::from_be_bytes)
    }

    pub(crate) fn signed(&mut self) -> Option<i16> {
        self.array().map(i16::from_be_bytes)
    }

    pub(crate) fn long(&mut self) -> Option<u32> {
        self.array().map(u32::from_be_bytes)
    }

    pub(crate) fn signed_long(&mut self) -> Option<i32> {
        self.array().map(i32::from_be_bytes)
    }

    /// Bytes with their length before them in four bytes.
    pub(crate) fn block(&mut self) -> Option<&'a [u8]> {
        let len = self.long()? as usize;
        self.take(len)
    }
}

pub(crate) fn word(data: &[u8], at: usize) -> Option<u16> {
    Bytes::new(data.get(at..)?).word()
}

pub(crate) fn signed(data: &[u8], at: usize) -> Option<i16> {
    word(data, at).map(|n| n as i16)
}

pub(crate) fn long(data: &[u8], at: usize) -> Option<usize> {
    Bytes::new(data.get(at..)?).long().map(|n| n as usize)
}
