//! Numbers in the bytes of a file, the low byte first.

/// Two bytes, or 0 if they are not there.
pub(crate) fn word(data: &[u8], at: usize) -> u16 {
    data.get(at..).and_then(|rest| rest.first_chunk()).map_or(0, |bytes| u16::from_le_bytes(*bytes))
}

/// The same with four bytes.
pub(crate) fn long(data: &[u8], at: usize) -> u32 {
    data.get(at..).and_then(|rest| rest.first_chunk()).map_or(0, |bytes| u32::from_le_bytes(*bytes))
}

/// The same as a place or a length.
pub(crate) fn size(data: &[u8], at: usize) -> usize {
    usize::try_from(long(data, at)).unwrap_or(usize::MAX)
}

/// The word with this number, counted from 0.
pub(crate) fn nth(data: &[u8], n: usize) -> u16 {
    word(data, 2 * n)
}

/// All words.
pub(crate) fn words(data: &[u8]) -> impl Iterator<Item = u16> {
    data.as_chunks::<2>().0.iter().map(|bytes| u16::from_le_bytes(*bytes))
}

/// Text of two bytes a letter, up to its nought.
pub(crate) fn wide_text(data: &[u8]) -> String {
    let units: Vec<u16> = words(data).take_while(|&unit| unit != 0).collect();
    String::from_utf16_lossy(&units)
}
