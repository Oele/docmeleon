//! The sets of letters that a file can be in.

use docmeleon_packing::charset;

/// The letters from C0 on in KOI-8 for Czech.
const KOI8: [char; 64] = [
    '┌', 'á', '└', 'č', 'ď', 'ě', 'ŕ', '─', 'ü', 'í', 'ů', 'ĺ', 'ľ', 'ö', 'ň', 'ó', 'ô', 'ä', 'ř', 'š', 'ť',
    'ú', '├', 'é', 'à', 'ý', 'ž', '┬', 'ˇ', '´', '°', '┼', '┐', 'Á', '┘', 'Č', 'Ď', 'Ě', 'Ŕ', '│', 'Ü', 'Í',
    'Ů', 'Ĺ', 'Ľ', 'Ö', 'Ň', 'Ó', 'Ô', 'Ä', 'Ř', 'Š', 'Ť', 'Ú', '┤', 'É', 'À', 'Ý', 'Ž', '┴', '˝', 'ˆ',
    '\u{a0}', ' ',
];

/// A set of letters.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Set {
    #[default]
    Kamenicky,
    /// Code page 852 of DOS.
    Latin2,
    Koi8,
    Iso,
}

impl Set {
    pub(crate) fn of(number: u32) -> Option<Set> {
        [Set::Kamenicky, Set::Latin2, Set::Koi8, Set::Iso].get(usize::try_from(number).ok()?).copied()
    }

    /// The character of a byte.
    pub(crate) fn character(self, byte: u8) -> char {
        let of = |page: u16| charset::decode(page, &[byte]).chars().next().unwrap_or(charset::UNKNOWN);
        match (self, byte) {
            (_, 0..0x80) => char::from(byte),
            (Set::Kamenicky, _) => charset::kamenicky(byte),
            (Set::Latin2, _) => of(852),
            (Set::Koi8, 0xc0..) => KOI8[usize::from(byte - 0xc0)],
            (Set::Koi8, _) => charset::UNKNOWN,
            (Set::Iso, _) => of(charset::ISO_LATIN_2),
        }
    }
}
