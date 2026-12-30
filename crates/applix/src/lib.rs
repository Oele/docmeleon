//! Reads the documents of Applix Words, the word processor of Applixware (and before that of Aster*x) for Unix and Linux.
//!
//! A file is text: statements between angle brackets, one after the other. [`File`] is the first layer; [`read`] makes a document of it
//! and says what was lost. Applix published what the statements are.

mod fields;
mod file;
mod flow;
mod looks;
mod pages;
mod read;
mod syntax;

use docmeleon_core::{Error, Limits, Losses};
use docmeleon_text::Document;

pub use file::{File, is_applix};
pub use read::read;

/// Reads the document in the bytes of a file, and says what of it the document does not have.
pub fn open(data: &[u8], limits: &Limits) -> Result<(Document, Losses), Error> {
    read(&File::parse(data)?, limits)
}
