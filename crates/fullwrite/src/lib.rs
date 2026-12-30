//! Reads the documents of FullWrite and FullWrite Professional, word processors for the classic Macintosh.
//!
//! All of a document is in the first part of the file; the second part (its resources) says nothing of it. The file is a number of
//! pieces, with tables of them at its end: one piece for each text, picture, header and note, a list of the things that the texts
//! name by a number, and what the document says of itself. [`File`] is the first layer, the pieces of a file; [`read`] makes a
//! document of them and says what was lost. No description of the format is known: what it says was found in files.

mod file;
mod flow;
mod items;
mod lines;
mod looks;
mod read;

use docmeleon_core::{Error, Limits, Losses};
use docmeleon_text::Document;

pub use file::{File, is_fullwrite};
pub use read::read;

/// Reads the document in the bytes of a file, and says what of it the document does not have.
pub fn open(data: &[u8], limits: &Limits) -> Result<(Document, Losses), Error> {
    read(&File::parse(data)?, limits)
}
