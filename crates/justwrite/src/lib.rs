//! Reads the documents of JustWrite and Q&A Write, one word processor of Symantec for Windows under two names.
//!
//! A file has a head and then blocks, most of them packed. A document in it, and each header, footer and frame, has a record, a text,
//! a list of codes with the places in the text from which they hold, and objects that the codes name by their numbers: formats of
//! paragraphs, sections, outlines and frames. [`File`] is the first layer; [`read`] makes a document of it, and says what was lost.
//! There is no published description of these files that we know of: this was worked out from files.

mod file;
mod frames;
mod looks;
mod objects;
mod outlines;
mod pack;
mod parts;
mod read;
mod sections;
mod story;
mod tables;

use docmeleon_core::{Error, Limits, Losses};
use docmeleon_text::Document;

pub use file::{Block, File, Head, Moment, is_just_write};
pub use read::read;

/// Reads the document in the bytes of a file, and says what of it the document does not have.
pub fn open(data: &[u8], limits: &Limits) -> Result<(Document, Losses), Error> {
    read(&File::parse(data)?, limits)
}
