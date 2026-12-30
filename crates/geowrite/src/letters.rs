//! The letters of the system. From 0x80 on they are those of the Macintosh, but for a few.

use std::borrow::Cow;

use docmeleon_packing::charset;

/// Where the sign of the makers of the system stands, which no other set of letters has.
const LOGO: u8 = 0xf0;

/// What a byte of a text is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Letter {
    Text(char),
    Tab,
    /// The end of a paragraph.
    End,
    /// The end of a section, and of the paragraph before it.
    Section,
    /// The end of a column or a page, and of the paragraph before it.
    Break,
    /// A picture or a field, which a list tells more of.
    Graphic,
    Nothing,
    Unknown,
}

pub(crate) fn letter(byte: u8) -> Letter {
    Letter::Text(match byte {
        0x09 => return Letter::Tab,
        0x0b => return Letter::Section,
        0x0c => return Letter::Break,
        0x0d => return Letter::End,
        0x1a => return Letter::Graphic,
        0x00 | 0x19 => return Letter::Nothing,
        0x1b => '\u{2009}',
        0x1c => '\u{2002}',
        0x1d => '\u{2003}',
        0x1e => '\u{2011}',
        0x1f => '\u{ad}',
        0x20..=0x7e => char::from(byte),
        0xde => 'ý',
        0xdf => 'Ý',
        LOGO | 0..0x20 | 0x7f => return Letter::Unknown,
        _ => charset::old_mac_roman(byte),
    })
}

/// A name or the like, without what stands around it.
pub(crate) fn words(bytes: &[u8]) -> String {
    let text = bytes.iter().map(|&byte| match letter(byte) {
        Letter::Text(c) => Cow::Owned(c.to_string()),
        Letter::Tab | Letter::End => Cow::Borrowed(" "),
        _ => Cow::Borrowed(""),
    });
    text.collect::<String>().trim().to_owned()
}
