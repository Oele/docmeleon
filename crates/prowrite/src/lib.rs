//! Reads the documents of ProWrite, a word processor of New Horizons for the Amiga, from 1987 on.
//!
//! A file is an IFF form with the name `WORD`. [`File`] is the first layer, the chunks of a file; [`read`] makes a document of them and says
//! what was lost. New Horizons described the form for everybody in 1987; what later versions added was worked out from files.

mod file;
mod looks;
mod pages;
mod planes;
mod read;

use docmeleon_core::{Error, Limits, Losses};
use docmeleon_text::Document;

pub use file::{File, is_prowrite};
pub use read::read;

/// Reads the document in the bytes of a file, and says what of it the document does not have.
pub fn open(data: &[u8], limits: &Limits) -> Result<(Document, Losses), Error> {
    read(&File::parse(data)?, limits)
}
