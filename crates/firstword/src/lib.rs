//! Reads the documents of 1st Word and 1st Word Plus, word processors for the Atari ST, the Acorn Archimedes and the PC of 1985 to
//! about 1992 (`.doc`).
//!
//! [`File`] is the first layer: the bytes of a file; [`read`] makes a document of it and says what was lost. The makers' own guide
//! describes the codes of the first version; what came with 1st Word Plus is from documents of the time.

mod file;
mod letters;
mod lines;
mod paragraphs;
mod read;

use docmeleon_core::{Error, Limits, Losses};
use docmeleon_text::Document;

pub use file::{File, is_first_word};
pub use read::read;

/// Reads the document in the bytes of a file, and says what of it the document does not have.
pub fn open(data: &[u8], limits: &Limits) -> Result<(Document, Losses), Error> {
    read(&File::parse(data)?, limits)
}
