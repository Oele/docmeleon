//! The dots of pictures in later versions, which have all first bits of a picture, then all second bits, and so on.

/// Puts them as `ILBM` has them: each row with all its bits. What is not there is 0. Nothing if the rows cannot be so many.
pub(crate) fn in_rows(
    data: &[u8],
    is_packed: bool,
    row: usize,
    height: usize,
    planes: usize,
) -> Option<Vec<u8>> {
    // Two bytes become 128 at most.
    let len = row.checked_mul(height)?.checked_mul(planes)?;
    if len > (data.len() + 2).checked_mul(64)? {
        return None;
    }
    let unpacked = if is_packed { unpacked(data, len) } else { data[..len.min(data.len())].to_vec() };
    let mut rows = Vec::with_capacity(len);
    for at in 0..height * planes {
        let from = (at % planes * height + at / planes) * row;
        let there = unpacked.get(from..).unwrap_or_default();
        rows.extend(&there[..row.min(there.len())]);
        rows.resize((at + 1) * row, 0);
    }
    Some(rows)
}

/// So many bytes as they are, or one byte so many times, up to a length.
fn unpacked(data: &[u8], len: usize) -> Vec<u8> {
    let mut out = Vec::with_capacity(len);
    let mut rest = data;
    while let [count, more @ ..] = rest
        && out.len() < len
    {
        rest = match (*count, more) {
            (count @ 0..=127, more) => {
                let (bytes, after) = more.split_at((usize::from(count) + 1).min(more.len()));
                out.extend(bytes);
                after
            }
            (129.., [byte, after @ ..]) => {
                out.resize(out.len() + 257 - usize::from(*count), *byte);
                after
            }
            (_, more) => more,
        };
    }
    out.truncate(len);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_plane_after_the_other() {
        let rows = b"a0b0A0B0";
        assert_eq!(in_rows(rows, false, 2, 2, 2).as_deref(), Some(&b"a0A0b0B0"[..]));
        assert_eq!(in_rows(&rows[..5], false, 2, 2, 2).as_deref(), Some(&b"a0A\0b0\0\0"[..]));
        // Two bytes as they are, one that means nothing, and three times the same.
        assert_eq!(in_rows(b"\x01xy\x80\xfez?", true, 2, 3, 1).as_deref(), Some(&b"xyzzz\0"[..]));
        assert_eq!(in_rows(b"\xff", true, 2, 1, 1).as_deref(), Some(&b"\0\0"[..]));
        assert_eq!(in_rows(b"\x81x\x81x", true, 200, 1, 1).map(|rows| rows.len()), Some(200));
        assert_eq!(in_rows(b"\x81x", true, 8000, 65535, 9), None);
        assert_eq!(in_rows(b"", true, 0, 0, 1).as_deref(), Some(&b""[..]));
    }
}
