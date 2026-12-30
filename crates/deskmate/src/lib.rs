//! Reads the documents of Text, the word processor in DeskMate, which Tandy gave with its computers with DOS.
//!
//! A file has a short head and then the text: paragraphs that run on, with codes in them for looks, indents, numbers of pages and
//! drawings. [`File`] is the first layer; [`read`] makes a document of it, and says what was lost. There is no published description
//! of these files that we know of: this was worked out from files.

mod file;
mod read;

use docmeleon_core::{Error, Limits, Losses};
use docmeleon_text::Document;

pub use file::{Code, File, codes, is_deskmate};
pub use read::read;

/// Reads the document in the bytes of a file, and says what of it the document does not have.
pub fn open(data: &[u8], limits: &Limits) -> Result<(Document, Losses), Error> {
    read(&File::parse(data)?, limits)
}
