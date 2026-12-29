//! Reads and writes .doc, the documents of Word 97 to 2003 ([MS-DOC], [MS-CFB], [MS-ODRAW], [MS-OLEPS]), and reads those of Word 6
//! and 95, of Word 1 and 2 for Windows, and of Word 3, 4 and 5 for the Macintosh.
//!
//! [`File`] is the first layer: the streams, and with [`Records`] the tables of the file taken apart. [`read`] makes a document
//! of it and [`write()`] a file of a document; both say what was lost.

mod bytes;
mod fib;
mod file;
mod layout;
mod names;
mod old;
mod prl;
mod read;
mod records;
mod write;

pub use fib::Fib;
pub use file::{File, is_doc, is_early_windows_doc, is_mac_doc, is_old_doc};
pub use old::objects::ObjectOf;
pub use prl::{Prl, prls};
pub use read::read;
pub use records::{Font, LevelOf, ListOf, OverrideOf, Piece, Records, Run, SectionOf, StyleOf};
pub use write::write;

use docmeleon_core::{Error, Limits, Losses};
use docmeleon_text::Document;

/// The format's name in what belongs to it only.
pub(crate) const NAME: &str = "doc";

/// Reads the document in the bytes of a file.
pub fn open(data: &[u8], limits: &Limits) -> Result<(Document, Losses), Error> {
    read(&File::parse(data, limits)?, limits)
}

/// Writes a document as the bytes of a file.
pub fn save(document: &Document, limits: &Limits) -> Result<(Vec<u8>, Losses), Error> {
    let (file, losses) = write(document, limits)?;
    Ok((file.into_bytes(), losses))
}
