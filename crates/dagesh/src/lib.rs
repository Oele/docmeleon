//! Reads the documents of Dagesh and of Accent, word processors for Windows that write many languages in one text, also those that
//! go from right to left.
//!
//! A file is text with tags, a little like HTML: `<P>` begins a paragraph and `<B>` makes what follows bold. It can be packed.
//! [`File`] is the first layer; [`read`] makes a document of it and says what was lost. There is no published description of the
//! format that we know of: it was worked out from files.

mod fields;
mod file;
mod letters;
mod lists;
mod looks;
mod names;
mod pack;
mod pages;
mod read;
mod styles;
mod tables;

use docmeleon_core::{Error, Limits, Losses};
use docmeleon_text::Document;

pub use file::{File, Part, Tag, is_dagesh, parts};
pub use read::read;

/// Reads the document in the bytes of a file, and says what of it the document does not have.
pub fn open(data: &[u8], limits: &Limits) -> Result<(Document, Losses), Error> {
    read(&File::parse(data)?, limits)
}
