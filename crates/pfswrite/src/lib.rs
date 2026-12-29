//! Reads the documents of the word processors of Software Publishing for DOS: PFS:Write, which IBM sold as IBM Writing Assistant,
//! Professional Write that came after it, and the word processor of PFS:First Choice.
//!
//! A file is a head of fixed length and lines of text after it, as they were on the screen. First Choice has another head and other
//! codes than the rest, but the same thoughts behind them. [`File`] is the first layer, the head and the lines; [`read`] makes a
//! document of them and says what was lost. There is no published description of the format that we know of: it was worked out from
//! files.

mod file;
mod letters;
mod lines;
mod pages;
mod paragraphs;
mod read;

use docmeleon_core::{Error, Limits, Losses};
use docmeleon_text::Document;

pub use file::{Edition, File, is_pfswrite};
pub use read::read;

/// Reads the document in the bytes of a file, and says what of it the document does not have.
pub fn open(data: &[u8], limits: &Limits) -> Result<(Document, Losses), Error> {
    read(&File::parse(data)?, limits)
}
