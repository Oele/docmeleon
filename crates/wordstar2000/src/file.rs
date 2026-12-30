//! A file: text, and codes between bytes `7f`.
//!
//! A code by itself is `7f k 7f`, and one that says something `7f k … k 7f`, with `k` for what it is.

use std::borrow::Cow;

use docmeleon_core::Error;

/// How each file begins: the first code, and what it says.
const START: &[u8] = b"\x7f WS2000\xff";
/// The byte around codes.
const MARK: u8 = 0x7f;
/// The code of a ruler, of which the data are always as long and can be all bytes.
const RULER: u8 = b'[';
const RULER_LENGTH: usize = 128;
/// No code that was seen says more than this.
const LONGEST: usize = 250;

/// A file, of which only the start has been looked at.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct File<'a> {
    data: Cow<'a, [u8]>,
}

/// A part of a file, with where it begins.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Token<'a> {
    /// Text in code page 437, with `0a` at the end of a paragraph.
    Text(usize, &'a [u8]),
    /// A code, and what it says.
    Code(usize, u8, &'a [u8]),
    /// The byte of a code that has no end.
    Broken(usize),
}

/// Whether a file is one of WordStar 2000.
pub fn is_wordstar_2000(data: &[u8]) -> bool {
    data.starts_with(START)
}

impl<'a> File<'a> {
    /// Takes a file, and looks whether it is one of WordStar 2000.
    pub fn parse(data: &'a [u8]) -> Result<File<'a>, Error> {
        if is_wordstar_2000(data) {
            Ok(File { data: Cow::Borrowed(data) })
        } else {
            Err(Error::NotThisFormat)
        }
    }

    /// The bytes of the file.
    pub fn to_bytes(&self) -> Vec<u8> {
        self.data.to_vec()
    }

    /// The file with bytes of its own.
    pub fn into_owned(self) -> File<'static> {
        File { data: Cow::Owned(self.data.into_owned()) }
    }

    /// The parts of the file one after the other, also those behind the end of the text.
    pub fn tokens(&self) -> impl Iterator<Item = Token<'_>> {
        let mut at = 0;
        std::iter::from_fn(move || {
            let (token, length) = token(&self.data, at)?;
            at += length;
            Some(token)
        })
    }
}

/// What is at this place, and how many bytes it takes.
fn token(data: &[u8], at: usize) -> Option<(Token<'_>, usize)> {
    let rest = data.get(at..).filter(|rest| !rest.is_empty())?;
    if rest[0] != MARK {
        let length = rest.iter().position(|&byte| byte == MARK).unwrap_or(rest.len());
        return Some((Token::Text(at, &rest[..length]), length));
    }
    let Some((&kind, said)) = rest.get(1..).and_then(<[u8]>::split_first) else {
        return Some((Token::Broken(at), 1));
    };
    let end = [kind, MARK];
    let length = if said.first() == Some(&MARK) {
        return Some((Token::Code(at, kind, &[]), 3));
    } else if kind == RULER && said.get(RULER_LENGTH..RULER_LENGTH + 2) == Some(&end) {
        Some(RULER_LENGTH)
    } else {
        said[..said.len().min(LONGEST)].windows(2).position(|pair| pair == end)
    };
    Some(match length {
        Some(length) => (Token::Code(at, kind, &said[..length]), length + 4),
        None => (Token::Broken(at), 1),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tokens() {
        let mut data = b"\x7f WS2000\xff1.00 \x7f\x7f\x05\x7fbold\x7f\x05\x7f\n\x7f[".to_vec();
        data.extend([b'[', 0x7f].repeat(64));
        data.extend(b"[\x7fa\x7fz");
        let file = File::parse(&data).unwrap();
        let all: Vec<Token<'_>> = file.tokens().collect();
        let ruler = [b'[', 0x7f].repeat(64);
        let expected = [
            Token::Code(0, b' ', b"WS2000\xff1.00"),
            Token::Code(15, 5, b""),
            Token::Text(18, b"bold"),
            Token::Code(22, 5, b""),
            Token::Text(25, b"\n"),
            Token::Code(26, b'[', &ruler),
            Token::Text(158, b"a"),
            Token::Broken(159),
            Token::Text(160, b"z"),
        ];
        assert_eq!(all, expected);
        assert_eq!(File::parse(b"\x7f WS3000").unwrap_err(), Error::NotThisFormat);
    }
}
