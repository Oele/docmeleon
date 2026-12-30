//! Which letters the bytes are.

use docmeleon_packing::charset;

/// The letters of OS/2 in the west of Europe, and in its middle.
pub(crate) const WEST: u16 = 850;
const MIDDLE: u16 = 852;
/// Where the letters of fonts with signs are.
const SIGNS: u32 = 0xf000;
/// So many letters between two others tell that a text is not from the west.
const ENOUGH: usize = 2;

/// Which letters the bytes of texts are. A file does not say it. In words of the middle of Europe there are bytes that are signs in the
/// west, such as the ř that is a small 2 there.
pub(crate) fn page<'a>(texts: impl Iterator<Item = &'a [u8]>) -> u16 {
    let is_sign = |byte: u8| {
        let [west, middle] = [WEST, MIDDLE].map(|page| letter(byte, page, false));
        middle.is_alphabetic() && (!west.is_alphabetic() || matches!(west, 'ƒ' | 'ª' | 'º'))
    };
    let signs: Vec<bool> = (0..=255).map(is_sign).collect();
    let is_in_word = |three: &&[u8]| {
        signs[usize::from(three[1])] && three[0].is_ascii_alphabetic() && three[2].is_ascii_alphabetic()
    };
    let count = texts.flat_map(|text| text.windows(3)).filter(is_in_word).take(ENOUGH).count();
    if count == ENOUGH { MIDDLE } else { WEST }
}

/// The letter that a byte is.
pub(crate) fn letter(byte: u8, page: u16, has_signs: bool) -> char {
    match byte {
        b' '..=b'~' if !has_signs || byte == b' ' => char::from(byte),
        0..b' ' | 0x7f => charset::UNKNOWN,
        _ if has_signs => char::from_u32(SIGNS + u32::from(byte)).unwrap_or(charset::UNKNOWN),
        _ => charset::decode(page, &[byte]).chars().next().unwrap_or(charset::UNKNOWN),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn where_letters_are_from() {
        assert_eq!(
            page([&b"p\xfd\xa1li\xe7 \xa7lu\x9cou\x9fk\xec k\x85\xe5"[..], b"b\xd8hem v\xfdele"].into_iter()),
            MIDDLE
        );
        assert_eq!(
            page([&b"d\x82j\x85 vu, \x9c15, 20\xf8, \xab a na\x8bve gar\x87on"[..], b"m\xfd"].into_iter()),
            WEST
        );
    }
}
