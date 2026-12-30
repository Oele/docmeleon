//! Reads the word processor documents of AppleWorks GS, an integrated program of StyleWare and Claris for the Apple IIgs.
//!
//! A file has a header, and then the text, the header of its pages and their footer, each made in the same way. [`File`] is the first
//! layer; [`read`] makes a document of it and says what was lost. Apple published what the format is.

mod file;
mod looks;
mod read;

use docmeleon_core::{Error, Limits, Losses};
use docmeleon_text::Document;

pub use file::{File, is_apple_works_gs};
pub use read::read;

/// Reads the document in the bytes of a file, and says what of it the document does not have.
pub fn open(data: &[u8], limits: &Limits) -> Result<(Document, Losses), Error> {
    read(&File::parse(data)?, limits)
}
