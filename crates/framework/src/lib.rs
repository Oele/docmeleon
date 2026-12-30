//! Reads the documents of Framework, by Ashton-Tate and later Selections & Functions: Framework II to IV and later, for DOS.
//!
//! A document is an outline: frames in frames, with text, spreadsheets, databases, graphs and programs in them. [`File`] is the
//! first layer, the blocks that these are kept in; [`read`] makes a document of them and says what was lost. The format was worked
//! out from files.

mod file;
mod frame;
mod letters;
mod options;
mod paper;
mod paragraphs;
mod read;

use docmeleon_core::{Error, Limits, Losses};
use docmeleon_text::Document;

pub use file::{Block, File, is_framework};
pub use read::read;

/// Reads the document in the bytes of a file, and says what of it the document does not have.
pub fn open(data: &[u8], limits: &Limits) -> Result<(Document, Losses), Error> {
    read(&File::parse(data)?, limits)
}
