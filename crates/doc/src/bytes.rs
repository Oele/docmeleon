//! Numbers in bytes, the smaller byte first.

pub(crate) fn word(data: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes(data.get(at..at.checked_add(2)?)?.try_into().ok()?))
}

pub(crate) fn short(data: &[u8], at: usize) -> Option<i16> {
    word(data, at).map(|n| n as i16)
}

pub(crate) fn long(data: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(data.get(at..at.checked_add(4)?)?.try_into().ok()?))
}

/// As much of a part as is there.
pub(crate) fn part(data: &[u8], at: usize, len: usize) -> &[u8] {
    let end = at.saturating_add(len).min(data.len());
    data.get(at..end).unwrap_or_default()
}

/// Text in UTF-16, up to so many units.
pub(crate) fn wide(data: &[u8], at: usize, units: usize) -> String {
    let units = part(data, at, units.saturating_mul(2)).as_chunks().0;
    let units: Vec<u16> = units.iter().map(|unit| u16::from_le_bytes(*unit)).collect();
    String::from_utf16_lossy(&units)
}
