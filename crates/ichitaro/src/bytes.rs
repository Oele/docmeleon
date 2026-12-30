//! Numbers in bytes. The older files have them with the low byte first, the newer ones with the high byte first. Outside of the
//! bytes there is nothing: zero.

fn some<const N: usize>(data: &[u8], at: usize) -> [u8; N] {
    at.checked_add(N).and_then(|end| data.get(at..end)).and_then(|own| own.try_into().ok()).unwrap_or([0; N])
}

/// Two bytes, the low one first.
pub(crate) fn word(data: &[u8], at: usize) -> u16 {
    u16::from_le_bytes(some(data, at))
}

/// Four bytes, the low one first.
pub(crate) fn long(data: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(some(data, at))
}

/// Two bytes, the high one first.
pub(crate) fn high_word(data: &[u8], at: usize) -> u16 {
    u16::from_be_bytes(some(data, at))
}

/// Four bytes, the high one first.
pub(crate) fn high_long(data: &[u8], at: usize) -> u32 {
    u32::from_be_bytes(some(data, at))
}

/// So many bytes from there on, as far as there are any.
pub(crate) fn from(data: &[u8], at: usize, count: usize) -> &[u8] {
    let rest = data.get(at..).unwrap_or_default();
    &rest[..count.min(rest.len())]
}
