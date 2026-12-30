//! Makes files as DeskMate's Text does.

/// The head of a document with 60 lines on a page.
pub(crate) const HEAD: &[u8] = b"\rDOC\0\0\0\0\0\0\0\0\0\0\0\0\x3c\0\0\0\0\x01";

/// A file with this text.
pub(crate) fn file(text: &[u8]) -> Vec<u8> {
    [HEAD, text, b"\x1a"].concat()
}

/// A drawing with this in it.
pub(crate) fn drawing(data: &[u8]) -> Vec<u8> {
    let len = (data.len() as u32).to_le_bytes();
    [&[1][..], &len, data, &len[..2], &[2]].concat()
}
