//! Reads the documents of Lotus Word Pro, a word processor for Windows and OS/2 of 1995 and later, which came after Ami Pro (`.lwp`).
//!
//! [`File`] is the first layer: the bytes of a file; [`read`] makes a document of it and says what was lost. No description of the
//! format was ever published. What is here was learned from files of the time, from the small picture of its first page that each
//! file has in it, and from what LibreOffice shows of a file.

mod container;
mod file;
mod frames;
mod implode;
mod layouts;
mod letters;
mod lists;
mod objects;
mod pages;
mod paragraphs;
mod props;
mod read;
mod styles;
mod tables;

use docmeleon_core::{Error, Limits, Losses};
use docmeleon_text::Document;

pub use file::{File, is_word_pro};
pub use read::read;

/// Reads the document in the bytes of a file, and says what of it the document does not have.
pub fn open(data: &[u8], limits: &Limits) -> Result<(Document, Losses), Error> {
    read(&File::parse(data)?, limits)
}
