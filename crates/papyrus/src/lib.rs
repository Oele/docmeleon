//! Reads the documents of Papyrus, a word processor of R.O.M. logicware for the Atari ST and later for OS/2, Windows and the Mac.
//!
//! A file has blocks with names of four letters. The text is in one of them, line by line as the program had broken it, between the
//! frames that it stands in. [`File`] is the first layer; [`read`] makes a document of it and says what was lost. No description of
//! the format was ever published that we know of: what is known was worked out from files.

mod file;
mod frames;
mod looks;
mod objects;
mod pages;
mod pictures;
mod read;
mod styles;
mod tables;
mod text;
mod tokens;

use docmeleon_core::{Error, Limits, Losses};
use docmeleon_text::Document;

pub use file::{File, is_papyrus};
pub use read::read;

/// Reads the document in the bytes of a file, and says what of it the document does not have.
pub fn open(data: &[u8], limits: &Limits) -> Result<(Document, Losses), Error> {
    read(&File::parse(data)?, limits)
}
