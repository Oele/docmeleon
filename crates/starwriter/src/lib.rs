//! Reads the documents of StarWriter (`.sdw`) and its templates (`.vor`): of StarWriter 2, and of the one in StarOffice 3 to 5.
//!
//! [`File`] is the first layer: the bytes of a file; [`read`] makes a document of it and says what was lost. No description of
//! these files was used. What is known of them is from the files themselves, and from what LibreOffice shows of files that were made
//! or changed for it.

mod attributes;
mod bytes;
mod early;
mod fields;
mod file;
mod frames;
mod info;
mod letters;
mod lists;
mod pages;
mod pictures;
mod pool;
mod read;
mod story;
mod tables;

use docmeleon_core::{Error, Limits, Losses};
use docmeleon_text::Document;

pub use file::{File, is_starwriter};
pub use read::read;

/// Reads the document in the bytes of a file, and says what of it the document does not have.
pub fn open(data: &[u8], limits: &Limits) -> Result<(Document, Losses), Error> {
    read(&File::parse(data)?, limits)
}
