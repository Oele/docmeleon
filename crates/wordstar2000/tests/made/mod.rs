//! Files of WordStar 2000, made here.

#![allow(dead_code, reason = "not every test needs all of it")]

pub(crate) const BOLD: &[u8] = b"\x7f\x05\x7f";
pub(crate) const UNDERLINE: &[u8] = b"\x7f\x06\x7f";
/// The end of a line that is not one of a paragraph.
pub(crate) const SOFT: &[u8] = b"\x7f\x03\x7f";
pub(crate) const OVER: &[u8] = b"\x7f\x11\x7f";
pub(crate) const CENTER: &[u8] = b"\x7f\x13\x7f";
pub(crate) const RIGHT: &[u8] = b"\x7f?\x7f";

/// A code with something in it.
pub(crate) fn code(kind: u8, said: &[u8]) -> Vec<u8> {
    [&[0x7f, kind], said, &[kind, 0x7f]].concat()
}

/// A ruler: the one before it, which does not count, and the new one.
pub(crate) fn ruler(left: u8, right: u8, stops: &[(u8, u8)]) -> Vec<u8> {
    let mut said = vec![0xff; 64];
    said.extend([left, right]);
    said.extend(stops.iter().flat_map(|&(kind, column)| [kind, column]));
    said.resize(128, 0xff);
    code(b'[', &said)
}

/// Every five columns.
pub(crate) const STOPS: [(u8, u8); 6] = [(1, 6), (1, 11), (1, 16), (1, 21), (1, 26), (1, 31)];

/// The format that a document begins with, with more codes in it.
pub(crate) fn format(more: &[u8]) -> Vec<u8> {
    let mut data = code(b' ', b"WS2000\xff1.00\xff\xff PRINTER.PDF      0");
    data.extend(code(b'!', b"Release\xff3.00\xff\xff "));
    data.extend(code(b'+', b"1988  3 14"));
    data.extend(b"\x7fu\x7f");
    data.extend(code(0x1c, b" 0  0"));
    data.extend(b"\n");
    data.extend(code(b'^', b"  6"));
    data.extend(code(b'_', b"  6"));
    data.extend(ruler(1, 65, &STOPS));
    data.extend(code(b'a', b" 66"));
    data.extend(code(b'\\', b" 10"));
    data.extend(code(b']', b" 10"));
    data.extend(code(b'b', b"10"));
    data.extend(code(b'g', b"0"));
    data.extend(more);
    data.extend(b"\x7fv\x7f");
    data
}

/// A document with this text, and behind it what a program leaves there.
pub(crate) fn file(more: &[u8], text: &[u8]) -> Vec<u8> {
    [&format(more), text, b"\x7f\x01\x7f\x0c\x01}no text\x7fI\xff\n"].concat()
}
