//! What a letter in a file is. The Atari ST and the Acorn have sets of their own.

use docmeleon_packing::charset;

/// What RISC OS has between 80 and 9F; above that it is Latin-1.
const RISC_OS: [char; 32] = [
    '€',
    'Ŵ',
    'ŵ',
    '◰',
    '\u{1fbc0}',
    'Ŷ',
    'ŷ',
    '⁷',
    '⇦',
    '⇨',
    '⇩',
    '⇧',
    '…',
    '™',
    '‰',
    '•',
    '‘',
    '’',
    '‹',
    '›',
    '“',
    '”',
    '„',
    '–',
    '—',
    '−',
    'Œ',
    'œ',
    '†',
    '‡',
    'ﬁ',
    'ﬂ',
];

/// The Atari shows signs for the codes below 20 as well. These are those that a text can have.
const BELOW: [(u8, char); 17] = [
    (0x01, '⇧'),
    (0x02, '⇩'),
    (0x03, '⇨'),
    (0x04, '⇦'),
    (0x05, '\u{1fbbd}'),
    (0x06, '\u{1fbbe}'),
    (0x07, '\u{1fbbf}'),
    (0x08, '✓'),
    (0x10, '\u{1fbf0}'),
    (0x11, '\u{1fbf1}'),
    (0x12, '\u{1fbf2}'),
    (0x13, '\u{1fbf3}'),
    (0x14, '\u{1fbf4}'),
    (0x15, '\u{1fbf5}'),
    (0x16, '\u{1fbf6}'),
    (0x17, '\u{1fbf7}'),
    (0x1a, 'ə'),
];

/// The character of a byte, if it has one.
pub(crate) fn character(byte: u8, is_acorn: bool) -> Option<char> {
    match byte {
        0x20..0x7f => Some(char::from(byte)),
        0x80..0xa0 if is_acorn => Some(RISC_OS[usize::from(byte - 0x80)]),
        0xa0.. if is_acorn => Some(char::from(byte)),
        0x80.. => Some(charset::atari_st(byte)),
        _ if is_acorn => None,
        0x7f => Some('⌂'),
        _ => BELOW.iter().find(|(code, _)| *code == byte).map(|(_, sign)| *sign),
    }
}
