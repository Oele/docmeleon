//! `SYMBOL` fields: one character of a font. Word gives them no result.

use docmeleon_core::Length;
use docmeleon_packing::charset;
use docmeleon_text::CharProps;

/// What the instruction says.
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct Symbol {
    pub(crate) code: u32,
    /// Else the code is one of the font's own character set.
    pub(crate) is_unicode: bool,
    pub(crate) font: Option<String>,
    pub(crate) size: Option<Length>,
}

impl Symbol {
    pub(crate) fn of(instruction: &str) -> Option<Symbol> {
        // What is between quotes is one word.
        let mut words = Vec::new();
        for (i, part) in instruction.split('"').enumerate() {
            if i % 2 == 1 { words.push(part) } else { words.extend(part.split_whitespace()) }
        }
        let mut words = words.into_iter();
        words.next().filter(|name| name.eq_ignore_ascii_case("SYMBOL"))?;
        let code = words.next()?;
        let code = match code.strip_prefix("0x").or_else(|| code.strip_prefix("0X")) {
            Some(digits) => u32::from_str_radix(digits, 16).ok()?,
            None => code.parse().ok()?,
        };
        let mut symbol = Symbol { code, is_unicode: code > 0xff, ..Symbol::default() };
        while let Some(word) = words.next() {
            match word {
                "\\f" => symbol.font = words.next().map(str::to_owned),
                "\\s" => {
                    let points = words.next().and_then(|n| n.parse().ok()).filter(|n| (1..=1638).contains(n));
                    symbol.size = points.map(Length::points);
                }
                "\\u" => symbol.is_unicode = true,
                // Shift-JIS, which no file that we have uses.
                "\\j" => return None,
                _ => {}
            }
        }
        Some(symbol)
    }

    /// Whether a text with these looks is what a field with those of `around` shows, in a file with the character set of
    /// Western Windows. The font of the text may have signs in the place of letters.
    pub(crate) fn is(&self, text: &str, looks: &CharProps, around: &CharProps, has_signs: bool) -> bool {
        let mut chars = text.chars();
        let (Some(c), None) = (chars.next(), chars.next()) else { return false };
        let is_code = if self.is_unicode {
            u32::from(c) == self.code
        } else if has_signs {
            self.code > 0x20 && u32::from(c) == 0xf000 + self.code
        } else {
            charset::windows_west(c).map(u32::from) == Some(self.code)
        };
        let is_font = match &self.font {
            Some(name) => looks.font.as_deref().is_some_and(|font| font.eq_ignore_ascii_case(name)),
            None => looks.font == around.font,
        };
        let same = CharProps { font: looks.font.clone(), size: self.size.or(around.size), ..around.clone() };
        is_code && is_font && *looks == same
    }
}
