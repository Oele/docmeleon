//! Numbers with the lowest byte first, as DOS and Windows have them.

pub(crate) fn word(data: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes(data.get(at..at.checked_add(2)?)?.try_into().ok()?))
}

pub(crate) fn long(data: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(data.get(at..at.checked_add(4)?)?.try_into().ok()?))
}

/// So many bytes from a place on.
pub(crate) fn part(data: &[u8], at: u32, len: u32) -> Option<&[u8]> {
    let at = at as usize;
    data.get(at..at.checked_add(len as usize)?)
}

/// Text of two bytes for each character, or four for a rare one. It takes three for each two at most.
pub(crate) fn utf16(data: &[u8]) -> String {
    let units = data.as_chunks().0.iter().map(|unit| u16::from_le_bytes(*unit));
    char::decode_utf16(units).map(|c| c.unwrap_or(char::REPLACEMENT_CHARACTER)).collect()
}
