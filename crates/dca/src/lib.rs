//! Reads documents in DCA/RFT, the "revisable-form text" of IBM's Document Content Architecture: how DisplayWrite and the
//! other word processors of IBM gave their documents to each other from 1983 on.
//!
//! A file is a row of fields, each with its length and what it is, and letters are in EBCDIC. [`File`] is the first layer, the
//! fields of a file; [`read`] makes a document of them and says what was lost. It follows IBM's own description. The final form
//! (DCA/FFT), which only tells a printer what to do, is another format.

mod codes;
mod file;
mod fonts;
mod formats;
mod letters;
mod lines;
mod read;

use docmeleon_core::{Error, Limits, Losses};
use docmeleon_text::Document;

pub use file::{Field, File, is_dca};
pub use read::read;

/// Reads the document in the bytes of a file, and says what of it the document does not have.
pub fn open(data: &[u8], limits: &Limits) -> Result<(Document, Losses), Error> {
    read(&File::parse(data)?, limits)
}
