//! Reads the documents of Final Writer and Final Copy, word processors of SoftWood for the Amiga.
//!
//! A file is an IFF form with the name `SWRT`. [`File`] is the first layer, the chunks of a file; [`read`] makes a document of them and says
//! what was lost. No description of it was ever published that we know of: what is known was worked out from files.

mod file;
mod looks;
mod pages;
mod read;
mod styles;

use docmeleon_core::{Error, Limits, Losses};
use docmeleon_text::Document;

pub use file::{File, is_final_writer};
pub use read::read;

/// Reads the document in the bytes of a file, and says what of it the document does not have.
pub fn open(data: &[u8], limits: &Limits) -> Result<(Document, Losses), Error> {
    read(&File::parse(data)?, limits)
}
