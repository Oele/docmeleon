//! Reads the documents of Signum!, the word processor of the Atari ST that puts each letter at a place of its own on the page.
//!
//! A file is a row of chunks: the names of the fonts, the settings, the pages, the text and the pictures. The text is lines, and a line is
//! letters with how far each is from the one before. [`File`] is the first layer; [`read`] makes running text of it, with words and
//! paragraphs, and says what was lost. There is no published description of the format that we used: it was worked out from files.

mod bands;
mod file;
mod letters;
mod lines;
mod pages;
mod paragraphs;
mod pictures;
mod read;
mod widths;

use docmeleon_core::{Error, Limits, Losses};
use docmeleon_text::Document;

pub use file::{Chunk, File, Letter, Line, Page, Placed, Row, Settings, is_signum};
pub use read::read;

/// Reads the document in the bytes of a file, and says what of it the document does not have.
pub fn open(data: &[u8], limits: &Limits) -> Result<(Document, Losses), Error> {
    read(&File::parse(data)?, limits)
}
