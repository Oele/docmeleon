//! Makes files as ST Writer does.

/// What files begin with, and tab stops at each fifth column.
pub(crate) const MARK: &[u8] = b"Do Run Run STWRITER.PRG\0";
pub(crate) const TABS: [u8; 10] = [0x08, 0x42, 0x10, 0x84, 0x21, 0x08, 0x42, 0x10, 0x84, 0x21];

/// How a new document is to be printed, as the program puts it on the first line.
pub(crate) const USUAL: &[u8] = b"\x0212 \x044 \x070 \x095 \x0a0 \x0c10 \x1270 \x132 \x1412 \x19132\0";

/// A file with this text, of which `\0` ends the lines.
pub(crate) fn file(text: &[u8]) -> Vec<u8> {
    [MARK, &TABS, text].concat()
}

/// The same, with the first line that a new document has.
pub(crate) fn usual(text: &[u8]) -> Vec<u8> {
    file(&[USUAL, text].concat())
}
