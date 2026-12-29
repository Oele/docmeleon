//! WordPerfect's graphics: version 1 (WordPerfect Corporation, WordPerfect 5.1 Developer's Toolkit, "WordPerfect Graphics File
//! Format") and version 2, of WordPerfect 6 and later (Corel, "Presentations Graphics File Format"). Both are records: what, how
//! long, and numbers with their lowest byte first. Y goes up.

mod colors;
mod one;
mod patterns;
mod text;
mod two;

use docmeleon_core::Error;

use crate::bytes::Bytes;
use crate::draw::Drawing;

/// Reads a picture.
pub(crate) fn read(data: &[u8], out: &mut Drawing) -> Result<(), Error> {
    if !data.starts_with(b"\xffWPC") || data.get(9) != Some(&0x16) {
        return Err(Error::NotThisFormat);
    }
    let start = Bytes { data, at: 4 }.little_long().ok_or(Error::NotThisFormat)? as usize;
    if data.get(12..14) != Some(&[0, 0]) {
        return Err(Error::Protected);
    }
    let records = data.get(start..).ok_or(Error::NotThisFormat)?;
    match data[10] {
        1 => one::read(records, out),
        2 => two::read(records, out),
        _ => Err(Error::UnsupportedVersion),
    }
}

/// How large a dot of a pattern is, in inches.
const DOT: f64 = 1.0 / 75.0;
/// How thick the thinnest line is, in inches.
const THIN: f64 = 1.0 / 144.0;

/// A length, or a count of records: in a byte, or after one of 255 in a word, or in two words, the higher first with its highest bit
/// set.
fn count(bytes: &mut Bytes<'_>) -> Option<usize> {
    let byte = bytes.byte()?;
    if byte != 0xff {
        return Some(byte.into());
    }
    let word = usize::from(bytes.little()?);
    if word & 0x8000 == 0 {
        return Some(word);
    }
    Some((word & 0x7fff) << 16 | usize::from(bytes.little()?))
}
