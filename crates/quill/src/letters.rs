//! The letters of the QL.

use docmeleon_packing::charset;

/// Those from 0x7f on; the others are of ASCII, but for one.
const HIGH: [char; 65] = [
    '©', 'ä', 'ã', 'å', 'é', 'ö', 'õ', 'ø', 'ü', 'ç', 'ñ', 'æ', 'œ', 'á', 'à', 'â', 'ë', 'è', 'ê', 'ï', 'í',
    'ì', 'î', 'ó', 'ò', 'ô', 'ú', 'ù', 'û', 'ß', '¢', '¥', '`', 'Ä', 'Ã', 'Å', 'É', 'Ö', 'Õ', 'Ø', 'Ü', 'Ç',
    'Ñ', 'Æ', 'Œ', 'α', 'δ', 'θ', 'λ', 'μ', 'π', 'φ', '¡', '¿', 'Ƨ', '§', '¤', '«', '»', '°', '÷', '←', '→',
    '↑', '↓',
];

/// The code page of DOS that those of the other computers have.
const DOS: u16 = 437;

/// A letter of a file. `None` for what is not one.
pub(crate) fn letter(byte: u8, is_ql: bool) -> Option<char> {
    match byte {
        b'`' if is_ql => Some('£'),
        b' '..=b'~' => Some(byte.into()),
        0x7f.. if is_ql => HIGH.get(usize::from(byte) - 0x7f).copied(),
        0x80.. => charset::decode(DOS, &[byte]).chars().next(),
        _ => None,
    }
}
