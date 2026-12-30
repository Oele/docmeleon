//! Reads the documents and templates of WordStar for Windows, which was called Legacy before.
//!
//! A file is a set of groups: one for the text of each frame, one for the frames themselves, one for the styles, and so on. [`File`]
//! is the first layer, the groups and what is in them; [`read`] makes a document of them and says what was lost. The format was worked
//! out from files, with the program's help for what it could do.

mod codes;
mod file;
mod frames;
mod numbers;
mod pages;
mod pictures;
mod read;
mod story;
mod styles;
mod tables;

use docmeleon_core::{Error, Limits, Losses};
use docmeleon_text::Document;

pub use file::{File, Group, Item, is_wordstar_windows};
pub use read::read;

/// Reads the document in the bytes of a file, and says what of it the document does not have.
pub fn open(data: &[u8], limits: &Limits) -> Result<(Document, Losses), Error> {
    read(&File::parse(data)?, limits)
}
