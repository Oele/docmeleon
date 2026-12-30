//! Reads the documents of Wordworth, a word processor of Digita for the Amiga, and later for Windows, from 1991 on.
//!
//! A file is an IFF form with the name `WOWO`. [`File`] is the first layer, the chunks of a file; [`read`] makes a document of them and says
//! what was lost. Nobody described the form: all that is known of it was worked out from files and from the program's own help.

mod boxes;
mod file;
mod flow;
mod looks;
mod pages;
mod read;
mod styles;
mod tables;

use docmeleon_core::{Error, Limits, Losses};
use docmeleon_text::Document;

pub use file::{File, is_wordworth};
pub use read::read;

/// Reads the document in the bytes of a file, and says what of it the document does not have.
pub fn open(data: &[u8], limits: &Limits) -> Result<(Document, Losses), Error> {
    read(&File::parse(data)?, limits)
}
