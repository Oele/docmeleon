//! Reads and writes the documents of WordStar 3 to 7, the word processor for CP/M and DOS of 1982 to 1992.
//!
//! [`File`] is the first layer: a file with its header, its text and its styles; [`codes`] gives what is in the text. [`read`] makes a
//! document of it and [`write()`] a file of a document; both say what was lost. What the bytes mean is from WordStar International's
//! description of the files of release 7, from its manuals, and from documents of the time.

use docmeleon_core::{Error, Limits, Losses};
use docmeleon_text::Document;

mod codes;
mod dots;
mod file;
mod fonts;
mod letters;
mod read;
mod write;

pub use codes::{Code, Codes, codes};
pub use file::{File, Font, INHERITED, Parts, Style, Version, is_wordstar, version};
pub use read::read;
pub use write::write;

/// The name of the format, for what is its own in a document.
pub(crate) const NAME: &str = "wordstar";

/// Opens a document from the bytes of a file.
pub fn open(data: &[u8], limits: &Limits) -> Result<(Document, Losses), Error> {
    read(&File::parse(data)?, limits)
}

/// The bytes of a file of WordStar 5.5 with a document. Versions 6 and 7 have the same files.
pub fn save(document: &Document, limits: &Limits) -> Result<(Vec<u8>, Losses), Error> {
    write(document, limits).map(|(file, losses)| (file.to_bytes(), losses))
}
