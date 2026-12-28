//! `SYMBOL` fields as RTF has them.

use docmeleon_packing::charset;
use docmeleon_text::{CharProps, Symbol};

/// Whether a text with these looks is what this field with those of `around` shows, in a file with the character set of
/// Western Windows. The font of the text may have signs in the place of letters.
pub(crate) fn is_shown(
    symbol: &Symbol,
    text: &str,
    looks: &CharProps,
    around: &CharProps,
    has_signs: bool,
) -> bool {
    let mut chars = text.chars();
    let (Some(c), None) = (chars.next(), chars.next()) else { return false };
    let is_code = if symbol.is_unicode {
        u32::from(c) == symbol.code
    } else if has_signs {
        symbol.code > 0x20 && u32::from(c) == 0xf000 + symbol.code
    } else {
        charset::windows_west(c).map(u32::from) == Some(symbol.code)
    };
    let is_font = match &symbol.font {
        Some(name) => looks.font.as_deref().is_some_and(|font| font.eq_ignore_ascii_case(name)),
        None => looks.font == around.font,
    };
    let same = CharProps { font: looks.font.clone(), size: symbol.size.or(around.size), ..around.clone() };
    is_code && is_font && *looks == same
}
