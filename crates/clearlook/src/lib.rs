//! Reads the documents of Clearlook, a word processor for OS/2.
//!
//! The text of a page stands in cells, the cells in rows, and the rows in areas; an area can have more areas in it, that stand
//! beside its text. [`File`] is the first layer; [`read`] makes a document of it and says what was lost. The format was worked out
//! from files, many of which say of themselves how they were made.

mod fields;
mod file;
mod layout;
mod looks;
mod pictures;
mod read;
mod story;

use docmeleon_core::{Error, Limits, Losses};
use docmeleon_text::Document;

pub use file::{Area, Cell, Contents, File, Mark, Stop, Text, is_clearlook};
pub use read::read;

/// Reads the document in the bytes of a file, and says what of it the document does not have.
pub fn open(data: &[u8], limits: &Limits) -> Result<(Document, Losses), Error> {
    read(&File::parse(data)?, limits)
}
