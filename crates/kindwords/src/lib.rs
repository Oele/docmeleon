//! Reads the documents of KindWords, a word processor of The Disc Company for the Amiga.
//!
//! A file is a list of IFF: forms `FTXT` with text and forms `ILBM` with pictures. [`File`] is the first layer; [`read`] makes a
//! document of it and says what was lost. There is no published description of what KindWords puts into its forms that we know of: it was
//! worked out from files.

mod file;
mod read;

use docmeleon_core::{Error, Limits, Losses};
use docmeleon_text::Document;

pub use file::{Code, File, Part, Ruler, codes, is_kindwords};
pub use read::read;

/// Reads the document in the bytes of a file, and says what of it the document does not have.
pub fn open(data: &[u8], limits: &Limits) -> Result<(Document, Losses), Error> {
    read(&File::parse(data)?, limits)
}
