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
