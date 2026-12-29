//! What a file says of itself, in a stream that all programs of StarOffice have.

use docmeleon_text::Info;

use crate::bytes::Bytes;
use crate::letters;

/// Reads the stream. What it has that a document does not is counted.
pub(crate) fn info(data: &[u8]) -> Option<Info> {
    /// How long a stamp is: a name in a fixed number of letters, a date and a time.
    const STAMP: usize = 2 + 31 + 8;
    const TITLE: usize = 63;
    const COMMENT: usize = 255;
    const KEYWORDS: usize = 127;
    let mut bytes = Bytes(data);
    bytes.words()?;
    bytes.take(3)?;
    let set = bytes.word()? as u8;
    bytes.take(2)?;
    let mut fixed = |len: usize, all: usize| {
        let field = bytes.take(all)?;
        let mut own = Bytes(field);
        let n = usize::from(own.word()?).min(len);
        let words = letters::text(set, own.take(n)?);
        let words: String = words.chars().map(|c| if c.is_control() { ' ' } else { c }).collect();
        let words = words.trim();
        Some((!words.is_empty()).then(|| words.to_owned()))
    };
    let author = fixed(31, STAMP)?;
    for _ in 0..2 {
        fixed(31, STAMP)?;
    }
    let mut info = Info { author, ..Info::default() };
    info.title = fixed(TITLE, 2 + TITLE)?;
    info.subject = fixed(TITLE, 2 + TITLE).flatten();
    info.comment = fixed(COMMENT, 2 + COMMENT).flatten();
    info.keywords = fixed(KEYWORDS, 2 + KEYWORDS).flatten();
    Some(info)
}
