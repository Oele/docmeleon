//! Reads the documents of Text602, the word processor for DOS that most people in Czechoslovakia wrote with around 1990.
//!
//! A file is a text with commands: lines that begin with `@` or a dot, and codes between the letters. [`File`] is the first layer, the
//! lines of a file; [`read`] makes a document of them and says what was lost. There is no published description of the format that we
//! know of: it was worked out from files.

mod file;
mod letters;
mod lines;
mod pages;
mod paragraphs;
mod read;

use docmeleon_core::{Error, Limits, Losses};
use docmeleon_text::Document;

pub use file::{File, is_text602};
pub use read::read;

/// Reads the document in the bytes of a file, and says what of it the document does not have.
pub fn open(data: &[u8], limits: &Limits) -> Result<(Document, Losses), Error> {
    read(&File::parse(data)?, limits)
}
