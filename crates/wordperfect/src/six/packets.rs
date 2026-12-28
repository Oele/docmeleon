//! What is in the packets of the prefix.

use docmeleon_core::Rgb;
use docmeleon_packing::wordperfect::{Version, text_of};

/// The kinds of packets that this library reads or writes.
pub(super) const FILE_NAME: u8 = 0x07;
pub(super) const TEXT: u8 = 0x08;
pub(super) const BOOKMARK: u8 = 0x09;
pub(super) const COUNTER: u8 = 0x11;
pub(super) const SUMMARY: u8 = 0x12;
pub(super) const TARGET: u8 = 0x17;
pub(super) const INITIAL_FONT: u8 = 0x25;
pub(super) const STYLE: u8 = 0x30;
pub(super) const OUTLINE: u8 = 0x31;
pub(super) const CONTENT: u8 = 0x40;
pub(super) const BOX_STYLE: u8 = 0x41;
pub(super) const LINE: u8 = 0x42;
pub(super) const FILL: u8 = 0x43;
pub(super) const BORDER: u8 = 0x44;
pub(super) const FONT: u8 = 0x55;
pub(super) const TIME: u8 = 0x5e;
pub(super) const TABLE_NAME: u8 = 0x61;
pub(super) const NUMBER_FORMAT: u8 = 0x62;
pub(super) const DATE_FORMAT: u8 = 0x65;
pub(super) const TABLE_NUMBER: u8 = 0x66;
pub(super) const GRAPHICS: u8 = 0x6f;

/// The fields of the summary that a document has too.
pub(super) const ABSTRACT: u16 = 1;
pub(super) const AUTHOR: u16 = 5;
pub(super) const COMMENTS: u16 = 13;
pub(super) const NAME: u16 = 17;
pub(super) const KEYWORDS: u16 = 26;
pub(super) const SUBJECT: u16 = 46;

pub(super) fn word(data: &[u8], at: usize) -> Option<u16> {
    data.get(at..at.checked_add(2)?).map(|b| u16::from_le_bytes([b[0], b[1]]))
}

/// The same, or 0 if the data are too short.
pub(super) fn number(data: &[u8], at: usize) -> i32 {
    word(data, at).map_or(0, i32::from)
}

/// One that may be below 0.
pub(super) fn signed(data: &[u8], at: usize) -> i32 {
    word(data, at).map_or(0, |n| i32::from(n as i16))
}

/// Characters of two bytes each, up to one that is zero.
pub(super) fn words(data: &[u8]) -> impl Iterator<Item = [u8; 2]> {
    data.as_chunks::<2>().0.iter().copied().take_while(|b| *b != [0; 2])
}

/// The text of such characters. What has no character is left out.
pub(super) fn text(data: &[u8]) -> String {
    words(data).filter_map(|[character, set]| text_of(set, character, Version::Six)).collect()
}

/// A colour of three bytes, and a fourth that says how much of it there is, in percents.
pub(super) fn color(data: &[u8], at: usize) -> Option<Rgb> {
    let b = data.get(at..at.checked_add(4)?)?;
    let shade = u32::from(b[3].min(100));
    let mix = |c: u8| ((u32::from(c) * shade + 255 * (100 - shade) + 50) / 100) as u8;
    Some(Rgb::from_bytes([mix(b[0]), mix(b[1]), mix(b[2])]))
}

/// The languages, by the two letters that codes have.
pub(super) const LANGUAGES: [(&[u8; 2], &str); 32] = [
    (b"US", "en-US"),
    (b"EN", "en"),
    (b"UK", "en-GB"),
    (b"OZ", "en-AU"),
    (b"CE", "en-CA"),
    (b"AF", "af-ZA"),
    (b"CA", "ca-ES"),
    (b"CZ", "cs-CZ"),
    (b"HR", "hr-HR"),
    (b"DK", "da-DK"),
    (b"NL", "nl-NL"),
    (b"SU", "fi-FI"),
    (b"FR", "fr-FR"),
    (b"CF", "fr-CA"),
    (b"LF", "fr-CA"),
    (b"GA", "gl-ES"),
    (b"DE", "de-DE"),
    (b"SD", "de-CH"),
    (b"GR", "el-GR"),
    (b"MA", "hu-HU"),
    (b"IS", "is-IS"),
    (b"IT", "it-IT"),
    (b"JP", "ja-JP"),
    (b"NO", "nb-NO"),
    (b"PL", "pl-PL"),
    (b"BR", "pt-BR"),
    (b"PO", "pt-PT"),
    (b"RU", "ru-RU"),
    (b"SL", "sk-SK"),
    (b"SO", "sl-SI"),
    (b"ES", "es-ES"),
    (b"SV", "sv-SE"),
];
