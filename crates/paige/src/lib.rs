//! Reads the documents of Paige, a text engine that programs of many makers have in them: America Online for the Macintosh, Panorama,
//! Mariner Write and others.
//!
//! A file is a row of records of numbers and text. [`File`] is the first layer; [`read`] makes a document of it and says what was lost.
//! The format was worked out from files, one of which says of each look what it is.

mod file;
mod looks;
mod read;
mod story;

use docmeleon_core::{Error, Limits, Losses};
use docmeleon_text::Document;

pub use file::{File, Record, Value, is_paige};
pub use read::read;

/// Reads the document in the bytes of a file, and says what of it the document does not have.
pub fn open(data: &[u8], limits: &Limits) -> Result<(Document, Losses), Error> {
    read(&File::parse(data)?, limits)
}
