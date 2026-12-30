//! Reads the documents of ST Writer, the word processor that Atari gave away with the ST, and of its later editions: ST Writer Elite and
//! MagniWriter ST.
//!
//! A file has a mark, tab stops and then the text: lines that end where somebody typed Return, with the commands in it that say how
//! it is to be printed. [`File`] is the first layer; [`read`] makes a document of it, and says what was lost. What the commands do is
//! in the program's manuals; how a file has them was worked out from files.

mod bands;
mod file;
mod headings;
mod read;
mod settings;
mod survey;

use docmeleon_core::{Error, Limits, Losses};
use docmeleon_text::Document;

pub use file::{Code, File, Setting, codes, is_st_writer};
pub use read::read;

/// Reads the document in the bytes of a file, and says what of it the document does not have.
pub fn open(data: &[u8], limits: &Limits) -> Result<(Document, Losses), Error> {
    read(&File::parse(data)?, limits)
}
