//! What a line of text is made of: letters, and codes that change something from there on.

use docmeleon_packing::charset;

use crate::file::{number, short};

/// Before a code that has a letter of its own.
const CODE: u32 = 0;
/// Codes from this one on have bytes behind them, and those below it a number.
const WITH_BYTES: u8 = 0x60;
/// Letters below this one are codes as well.
const LETTERS: u32 = 0x20;
/// The code for a font in old files, which has one byte behind it.
const OLD_FONT: u32 = 0x0d;

/// Codes for letters: all below [`LETTERS`].
pub(crate) mod set {
    pub(crate) const SIZE: u8 = 1;
    pub(crate) const ON: u8 = 3;
    pub(crate) const OFF: u8 = 4;
    pub(crate) const RAISED: u8 = 5;
    pub(crate) const COLOR: u8 = 6;
    /// Two that stand in few files. They have to do with how wide letters are.
    pub(crate) const WIDTH: u8 = 7;
    pub(crate) const SPACING: u8 = 8;
    pub(crate) const FONT: u8 = 9;
    /// Whether the letters are a link, or the target of one.
    pub(crate) const LINK: u8 = 0x0c;
    /// Whether they are what a formula comes to.
    pub(crate) const FORMULA: u8 = 0x0d;
    pub(crate) const STYLE: u8 = 0x13;
    pub(crate) const LANGUAGE: u8 = 0x14;
    pub(crate) const MOVED: u8 = 0x18;
}

/// Codes for paragraphs, and for what stands between the letters.
pub(crate) mod code {
    /// Whether [`LINES`] is a length.
    pub(crate) const IS_FIXED: u8 = 0x20;
    pub(crate) const ALIGNMENT: u8 = 0x21;
    pub(crate) const STYLE: u8 = 0x24;
    pub(crate) const LINES: u8 = 0x40;
    pub(crate) const FIRST: u8 = 0x41;
    pub(crate) const LEFT: u8 = 0x42;
    pub(crate) const RIGHT: u8 = 0x43;
    pub(crate) const ABOVE: u8 = 0x45;
    pub(crate) const BELOW: u8 = 0x46;
    pub(crate) const HIGHLIGHT: u8 = 0x56;
    pub(crate) const TABS: u8 = 0x60;
    pub(crate) const ANCHOR: u8 = 0x80;
    pub(crate) const INDEX: u8 = 0x82;
    pub(crate) const ROW: u8 = 0x83;
    pub(crate) const LINK: u8 = 0x84;
    pub(crate) const TARGET: u8 = 0x85;
    pub(crate) const HTML: u8 = 0x86;
    pub(crate) const FORMULA: u8 = 0x87;
    pub(crate) const COMMENT: u8 = 0x88;
    pub(crate) const DELETED: u8 = 0x89;
    pub(crate) const PAGE_NUMBER: u8 = 0xa0;
    pub(crate) const NOTE: u8 = 0xa1;
    pub(crate) const NOTE_TEXT: u8 = 0xa2;
    pub(crate) const MERGE: u8 = 0xa3;
    pub(crate) const DATE: u8 = 0xa4;
    pub(crate) const FILE_NAME: u8 = 0xa8;
    pub(crate) const LABEL: u8 = 0xa9;
    pub(crate) const PAGE_COUNT: u8 = 0xaa;
}

/// One letter or code.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Token<'a> {
    Letter(char),
    Tab,
    /// A code for letters, and its number.
    Set(u8, u32),
    /// One for paragraphs, and its number.
    Number(u8, u32),
    /// One with bytes.
    Bytes(u8, &'a [u8]),
    /// Something that is no letter.
    Unknown,
    /// The line ends within a code.
    Broken,
}

/// Goes through a line, or through the attributes of a style.
#[derive(Clone, Debug)]
pub(crate) struct Tokens<'a> {
    data: &'a [u8],
    at: usize,
    is_old: bool,
}

impl<'a> Tokens<'a> {
    /// Letters are Unicode, and those of the Atari in an old file.
    pub(crate) fn new(data: &'a [u8], is_old: bool) -> Tokens<'a> {
        Tokens { data, at: 0, is_old }
    }

    fn token(&mut self) -> Option<Token<'a>> {
        if let Some(&byte) = self.data.get(self.at).filter(|&&byte| self.is_old && byte >= 0x80) {
            // Another byte follows, and we do not know what for.
            self.at += 2;
            return Some(Token::Letter(charset::atari_st(byte)));
        }
        let letter = number(self.data, &mut self.at)?;
        Some(match letter {
            CODE => {
                let code = *self.data.get(self.at)?;
                self.at += 1;
                if code < WITH_BYTES {
                    return Some(Token::Number(code, number(self.data, &mut self.at)?));
                }
                let len = number(self.data, &mut self.at)? as usize;
                let bytes = self.data.get(self.at..self.at.checked_add(len)?)?;
                self.at += len;
                Token::Bytes(code, bytes)
            }
            0x1b => Token::Letter('\u{ad}'),
            0x1c => Token::Tab,
            // Here a line may end, without a hyphen.
            0x1d => Token::Letter('\u{200b}'),
            0x1e => Token::Letter(' '),
            // The usual one is above. This one has a width of its own and ends no line.
            0x20 => Token::Letter('\u{a0}'),
            0x1f | 0x7f..0xa0 => Token::Unknown,
            OLD_FONT if self.is_old => {
                self.at += 1;
                Token::Set(set::FONT, u32::from(*self.data.get(self.at - 1)?))
            }
            code if code < LETTERS => Token::Set(code as u8, number(self.data, &mut self.at)?),
            letter => char::from_u32(letter).map_or(Token::Unknown, Token::Letter),
        })
    }
}

impl<'a> Iterator for Tokens<'a> {
    type Item = Token<'a>;

    fn next(&mut self) -> Option<Token<'a>> {
        if self.at >= self.data.len() {
            return None;
        }
        let token = self.token();
        if token.is_none() {
            self.at = self.data.len();
        }
        Some(token.unwrap_or(Token::Broken))
    }
}

/// The letters in a name, without what else may be there.
pub(crate) fn name(data: &[u8], is_old: bool) -> String {
    let letters = Tokens::new(data, is_old).filter_map(|token| match token {
        Token::Letter('\u{a0}') => Some(' '),
        Token::Letter(letter) => Some(letter),
        _ => None,
    });
    letters.collect()
}

/// The next name with its length before it.
pub(crate) fn short_name(data: &[u8], at: &mut usize, is_old: bool) -> Option<String> {
    short(data, at).map(|bytes| name(bytes, is_old))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn letters_and_codes() {
        let line = [
            b'a', 0x1e, 0x81, 0x5f, 1, 0x99, 0x00, 0, 0x21, 1, 0, 0x81, 1, 7, 0x1c, 0x1b, 0x7f, 0xc0, 0x22,
            0, 0x81, 2, 7,
        ];
        let tokens: Vec<Token<'_>> = Tokens::new(&line, false).collect();
        let expected = [
            Token::Letter('a'),
            Token::Letter(' '),
            Token::Letter('ß'),
            Token::Set(1, 3200),
            Token::Number(0x21, 1),
            Token::Bytes(0x81, &[7]),
            Token::Tab,
            Token::Letter('\u{ad}'),
            Token::Unknown,
            Token::Letter('•'),
            Token::Broken,
        ];
        assert_eq!(tokens, expected);
    }

    #[test]
    fn old_letters() {
        let tokens: Vec<Token<'_>> = Tokens::new(&[0x84, 0, b'b', 0x0d, 5, 0x9e], true).collect();
        assert_eq!(
            tokens,
            [Token::Letter('ä'), Token::Letter('b'), Token::Set(set::FONT, 5), Token::Letter('ß')]
        );
    }
}
