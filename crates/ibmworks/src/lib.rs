//! Reads the documents of IBM Works for OS/2, the word processor and more that came with OS/2 Warp.
//!
//! A file is a row of records: paragraphs, and what stands on the pages beside them. [`File`] is the first layer; [`read`] makes a
//! document of it and says what was lost. There is no published description of the format that we know of: it was worked out from
//! files.

mod file;
mod letters;
mod read;

use docmeleon_core::{Error, Limits, Losses};
use docmeleon_text::Document;

pub use file::{Cell, File, Font, Object, Paragraph, Record, Table, is_ibm_works};
pub use read::read;

/// Reads the document in the bytes of a file, and says what of it the document does not have.
pub fn open(data: &[u8], limits: &Limits) -> Result<(Document, Losses), Error> {
    read(&File::parse(data)?, limits)
}
