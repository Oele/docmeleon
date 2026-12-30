//! Reads the documents of Tempus Word, a word processor of CCD for the Atari ST.
//!
//! A file has a head, styles, tab stops, layouts of pages, headers and footers, and then the text as the program set it: page by page
//! and line by line, with codes in it. [`File`] is the first layer; [`read`] makes a document of it, in which paragraphs run on, and
//! says what was lost. There is no published description of these files that we know of: this was worked out from files.

mod file;
mod fonts;
mod indents;
mod looks;
mod numbers;
mod pages;
mod read;
mod story;

use docmeleon_core::{Error, Limits, Losses};
use docmeleon_text::Document;

pub use file::{Area, Band, Code, File, Half, Layout, Parts, Rect, Stop, Style, codes, is_tempus_word};
pub use read::read;

/// Reads the document in the bytes of a file, and says what of it the document does not have.
pub fn open(data: &[u8], limits: &Limits) -> Result<(Document, Losses), Error> {
    read(&File::parse(data)?, limits)
}
