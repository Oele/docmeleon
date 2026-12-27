//! Reads and writes the documents of MacWrite 1 to 5, Apple's word processor of 1984 to 1989. MacWrite II and Pro have
//! formats of their own.
//!
//! [`File`] is the first layer: a file with its parts, byte for byte. [`read`] makes a document of it and [`write`] a file of a
//! document; both say what was lost. What the bytes mean is from Apple's Macintosh Technical Notes 11 and 12, and from
//! documents of the time.

mod file;
mod fonts;
mod place;
mod read;
mod record;
mod write;

pub use file::{
    Alignment, Content, File, Icons, Item, LETTERS, Look, Parts, Picture, Place, Ruler, Text, Version,
    Window, is_macwrite,
};
pub use read::read;
pub use write::write;

use docmeleon_core::{Error, Limits, Losses};
use docmeleon_text::Document;

/// What is this format's own in a document has this name.
const NAME: &str = "macwrite";

/// Reads the document in the bytes of a file: those of its data fork.
pub fn open(data: &[u8], limits: &Limits) -> Result<(Document, Losses), Error> {
    read(&File::parse(data)?, limits)
}

/// Writes a document as the bytes of a file, as MacWrite 4.5 to 5.0 have it. A Macintosh knows it by its type `WORD` and its
/// creator `MACA`.
pub fn save(document: &Document, limits: &Limits) -> Result<(Vec<u8>, Losses), Error> {
    let (file, losses) = write(document, limits)?;
    Ok((file.to_bytes(), losses))
}
