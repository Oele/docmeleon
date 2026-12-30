//! Reads the documents of TextMaker, the word processor of SoftMaker for Windows, Linux and pocket computers: its own files and
//! templates of about 1994 to 2010.
//!
//! A file is a list of tables: one with the text, and others with the formats, styles, lists, borders and fonts that the text names
//! by number. [`File`] is the first layer; [`read`] makes a document of it and says what was lost. There is no published description
//! of the format: it was worked out from files.

mod bytes;
mod drawings;
mod fields;
mod file;
mod formats;
mod letters;
mod lines;
mod paragraphs;
mod places;
mod read;
mod story;
mod styles;
mod tables;

use docmeleon_core::{Error, Limits, Losses};
use docmeleon_text::Document;

pub use file::{File, Table, Version, is_textmaker};
pub use read::read;

/// Reads the document in the bytes of a file, and says what of it the document does not have.
pub fn open(data: &[u8], limits: &Limits) -> Result<(Document, Losses), Error> {
    read(&File::parse(data)?, limits)
}
