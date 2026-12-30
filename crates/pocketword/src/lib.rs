//! Reads the documents of Pocket Word, the word processor of Windows CE and of the first Pocket PCs.
//!
//! A file is a list of numbered blocks: fonts, page, paragraphs. [`File`] is the first layer; [`read`] makes a document of it and says
//! what was lost. There is no published description of the format that we know of: it was worked out from files.
//!
//! Pocket Word has a second format, whose files begin with `{\pwd`. That is RTF, and the reader for RTF takes it.

mod file;
mod read;

use docmeleon_core::{Error, Limits, Losses};
use docmeleon_text::Document;

pub use file::{Code, File, Font, Paper, Paragraph, Part, codes, is_pocket_word};
pub use read::read;

/// Reads the document in the bytes of a file, and says what of it the document does not have.
pub fn open(data: &[u8], limits: &Limits) -> Result<(Document, Losses), Error> {
    read(&File::parse(data)?, limits)
}
