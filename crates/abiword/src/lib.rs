//! Reads the documents of AbiWord, a word processor for Linux, Windows and others, of 1998 and later: `.abw`, the same packed by
//! gzip (`.zabw`), and templates (`.awt`).
//!
//! [`File`] is the first layer: the bytes of a file; [`read`] makes a document of it and says what was lost. The files are XML that says
//! what text is like in properties as those of style sheets. No description of them was found: what is read here is what the files
//! show.

mod file;
mod names;
mod props;
mod read;

use docmeleon_core::{Error, Limits, Losses};
use docmeleon_text::Document;

pub use file::{File, is_abiword};
pub use read::read;

/// Reads the document in the bytes of a file, and says what of it the document does not have.
pub fn open(data: &[u8], limits: &Limits) -> Result<(Document, Losses), Error> {
    read(&File::parse(data)?, limits)
}
