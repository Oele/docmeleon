//! Reads the documents of DeScribe, a word processor for OS/2 and later for Windows.
//!
//! A file has a list of its parts in front, and so has each of the frames that the text is in. [`File`] is the first layer, the
//! parts; [`read`] makes a document of them and says what was lost. The format was worked out from files.

mod file;
mod frame;
mod read;
mod style;
mod table;

use docmeleon_core::{Error, Limits, Losses};
use docmeleon_text::Document;

pub use file::{File, Part, is_describe};
pub use read::read;

/// Reads the document in the bytes of a file, and says what of it the document does not have.
pub fn open(data: &[u8], limits: &Limits) -> Result<(Document, Losses), Error> {
    read(&File::parse(data)?, limits)
}
