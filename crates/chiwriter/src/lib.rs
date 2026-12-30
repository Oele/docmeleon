//! Reads the documents of ChiWriter, a word processor of Horstmann Software Design for scientific texts on the PC.
//!
//! There are two formats, both of them text: that of versions 1 to 3, lines with codes as they stand on the screen, and that of version
//! 4, lists in brackets. [`File`] is the first layer; [`read`] makes a document of it and says what was lost. There is no published
//! description of them that we know of: they were worked out from files, and the signs of the fonts from the makers' own fonts.

mod file;
mod flow;
mod grid;
mod model;
mod new;
mod old;
mod read;
mod signs;

use docmeleon_core::{Error, Limits, Losses};
use docmeleon_text::Document;

pub use file::{File, Node, Part, is_chiwriter};
pub use read::read;

/// Reads the document in the bytes of a file, and says what of it the document does not have.
pub fn open(data: &[u8], limits: &Limits) -> Result<(Document, Losses), Error> {
    read(&File::parse(data)?, limits)
}
