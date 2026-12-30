//! Reads and writes .docx, the documents of Word 2007 and later (ECMA-376, ISO/IEC 29500).
//!
//! [`File`] is the first layer: the package, with its parts by their names. [`read`] makes a document of it and [`write()`] a
//! file of a document; both say what was lost.

mod file;
mod layout;
mod names;
mod read;
mod write;

pub use file::{File, Form, is_docx, is_word2003};
pub use read::read;
pub use write::write;

use docmeleon_core::{Error, Limits, Losses};
use docmeleon_text::Document;

/// The format's name in what belongs to it only.
pub(crate) const NAME: &str = "docx";

/// Reads the document in the bytes of a file.
pub fn open(data: &[u8], limits: &Limits) -> Result<(Document, Losses), Error> {
    read(&File::parse(data, limits)?, limits)
}

/// Writes a document as the bytes of a file.
pub fn save(document: &Document, limits: &Limits) -> Result<(Vec<u8>, Losses), Error> {
    let (file, losses) = write(document, limits)?;
    Ok((file.into_bytes(), losses))
}
