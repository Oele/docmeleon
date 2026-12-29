//! Reads the documents of SimpleText and TeachText, the programs for short texts that came with every Macintosh until Mac OS X.
//!
//! The text is in the first part of such a file, and its looks and pictures are resources in the second one. Without the second part it
//! is a text like any other, so this is only for files that still have both: in MacBinary, AppleSingle or BinHex. [`File`] is the first
//! layer, the parts of a file; [`read`] makes a document of them and says what was lost. Apple described how such a file is made.

mod file;
mod read;

use docmeleon_core::{Error, Limits, Losses};
use docmeleon_text::Document;

pub use file::{File, Kind, Look, Parts, kind};
pub use read::read;

/// Reads the document in the bytes of a file, and says what of it the document does not have.
pub fn open(data: &[u8], limits: &Limits) -> Result<(Document, Losses), Error> {
    read(&File::parse(data)?, limits)
}
