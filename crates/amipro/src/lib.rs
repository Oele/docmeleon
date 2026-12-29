//! Reads the documents of Lotus Ami Pro, a word processor for Windows of 1990 to 1994 (`.sam`).
//!
//! [`File`] is the first layer: the bytes of a file; [`read`] makes a document of it and says what was lost. What the numbers in
//! a file mean is from Lotus' help for its macro language, and from documents of the time. Word Pro, which came after it, has
//! files of another kind: this library knows them by their first bytes, and does not read them.

mod codes;
mod fields;
mod file;
mod frames;
mod letters;
mod lists;
mod pages;
mod read;
mod styles;
mod tables;

use docmeleon_core::{Error, Limits, Losses};
use docmeleon_text::Document;

pub use file::{File, is_amipro, is_word_pro};
pub use read::read;

/// Reads the document in the bytes of a file, and says what of it the document does not have.
pub fn open(data: &[u8], limits: &Limits) -> Result<(Document, Losses), Error> {
    read(&File::parse(data)?, limits)
}
