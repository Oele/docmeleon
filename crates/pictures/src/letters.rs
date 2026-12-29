//! What bytes are in a font that has signs in place of letters.

use docmeleon_core::How;
use docmeleon_packing::signs;

use crate::draw::Drawing;

/// The pieces of which large brackets are put together in Symbol, from 0xe6 on: a formula has them one above another.
const PIECES: &str = "⎛⎜⎝⎡⎢⎣⎧⎨⎩⎪\0\0\0\0⎮\0⎞⎟⎠⎤⎥⎦⎫⎬⎭";

/// The text that such bytes are. What is not known is lost, and shows as a sign that says so.
pub(crate) fn text(font: &str, bytes: &[u8], out: &mut Drawing) -> String {
    bytes.iter().map(|&byte| sign(font, byte, out)).collect()
}

pub(crate) fn sign(font: &str, byte: u8, out: &mut Drawing) -> char {
    if byte.is_ascii_control() {
        return ' ';
    }
    let piece = || {
        let piece = PIECES.chars().nth(usize::from(byte.checked_sub(0xe6)?));
        piece.filter(|&piece| piece != '\0' && font.eq_ignore_ascii_case("Symbol"))
    };
    signs::sign(font, char::from_u32(0xf000 + u32::from(byte)).unwrap_or(' ')).or_else(piece).unwrap_or_else(
        || {
            out.lose(How::Dropped);
            '\u{fffd}'
        },
    )
}

#[cfg(test)]
mod tests {
    use docmeleon_core::{Budget, Limits};

    use super::*;

    #[test]
    fn brackets_are_put_together_from_pieces() {
        let mut out = Drawing::new(Budget::new(&Limits::default()));
        assert_eq!(text("Symbol", b"\xe6\xe7\xe8 a\xf6\xf7\xf8", &mut out), "⎛⎜⎝ α⎞⎟⎠");
        assert_eq!(text("symbol", b"\xef\xf4\xfe", &mut out), "⎪⎮⎭");
    }
}
