//! Reads the documents of Word on the pocket computers of Psion: that of the Series 3 and its like (EPOC16), and that of the Series 5
//! and later (EPOC32), which has the same name and is another format.
//!
//! [`File`] is the first layer: the bytes, and which of the two it is. [`read`] makes a document of them and says what was lost.

mod bytes;
mod file;
mod five;
mod three;

use docmeleon_core::{Error, Limits, Losses};
use docmeleon_text::Document;

pub use file::{Edition, File, is_psion};

/// Reads the document in a file, and says what of it the document does not have.
pub fn read(file: &File<'_>, limits: &Limits) -> Result<(Document, Losses), Error> {
    match file.edition() {
        Edition::Series3 => three::read(file.data(), limits),
        Edition::Series5 => five::read(file.data(), limits),
    }
}

/// Reads the document in the bytes of a file, and says what of it the document does not have.
pub fn open(data: &[u8], limits: &Limits) -> Result<(Document, Losses), Error> {
    read(&File::parse(data)?, limits)
}
