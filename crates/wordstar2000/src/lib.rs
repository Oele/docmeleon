//! Reads the documents of WordStar 2000, the word processor that MicroPro made beside WordStar for the IBM PC, with other files.
//!
//! A file is text with codes in it. [`File`] is the first layer; [`read`] makes a document of it and says what was lost. There is no
//! published description of the format that we know of: it was worked out from files, some of which say what they show.

mod file;
mod paragraphs;
mod read;
mod settings;

use docmeleon_core::{Error, Limits, Losses};
use docmeleon_text::Document;

pub use file::{File, Token, is_wordstar_2000};
pub use read::read;

/// Reads the document in the bytes of a file, and says what of it the document does not have.
pub fn open(data: &[u8], limits: &Limits) -> Result<(Document, Losses), Error> {
    read(&File::parse(data)?, limits)
}
