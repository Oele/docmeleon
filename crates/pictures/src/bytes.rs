//! Reading numbers.

/// Bytes, and how far they were read.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Bytes<'a> {
    pub(crate) data: &'a [u8],
    pub(crate) at: usize,
}

/// Numbers with the first byte first (`big`) or last (`little`). There is nothing where the data ends.
impl<'a> Bytes<'a> {
    pub(crate) fn new(data: &'a [u8]) -> Bytes<'a> {
        Bytes { data, at: 0 }
    }

    pub(crate) fn rest(&self) -> &'a [u8] {
        self.data.get(self.at..).unwrap_or_default()
    }

    pub(crate) fn take(&mut self, n: usize) -> Option<&'a [u8]> {
        let taken = self.data.get(self.at..self.at.checked_add(n)?)?;
        self.at += n;
        Some(taken)
    }

    fn array<const N: usize>(&mut self) -> Option<[u8; N]> {
        self.take(N)?.try_into().ok()
    }

    pub(crate) fn byte(&mut self) -> Option<u8> {
        self.array().map(|[byte]| byte)
    }

    pub(crate) fn big(&mut self) -> Option<u16> {
        self.array().map(u16::from_be_bytes)
    }

    pub(crate) fn big_signed(&mut self) -> Option<i16> {
        self.array().map(i16::from_be_bytes)
    }

    pub(crate) fn big_long(&mut self) -> Option<u32> {
        self.array().map(u32::from_be_bytes)
    }

    /// A number with 16 bits after the point.
    pub(crate) fn big_fixed(&mut self) -> Option<f64> {
        self.array().map(|bytes| f64::from(i32::from_be_bytes(bytes)) / 65536.0)
    }

    pub(crate) fn little(&mut self) -> Option<u16> {
        self.array().map(u16::from_le_bytes)
    }

    pub(crate) fn little_signed(&mut self) -> Option<i16> {
        self.array().map(i16::from_le_bytes)
    }

    pub(crate) fn little_long(&mut self) -> Option<u32> {
        self.array().map(u32::from_le_bytes)
    }
}
