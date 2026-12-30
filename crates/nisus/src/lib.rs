//! Reads the documents of Nisus and Nisus Writer, word processors for the classic Macintosh.
//!
//! The first part of such a file is its text, as every program can read it. What the text looks like, its headers, its notes and its
//! pictures are resources in the second part. Without the second part it is a text like any other, so this is only for files that
//! still have both: in MacBinary, AppleSingle or BinHex. [`File`] is the first layer, the parts of a file; [`read`] makes a document
//! of them and says what was lost. No description of the format is known: what it says was found in files.

mod file;
mod flow;
mod looks;
mod numbers;
mod parts;
mod read;
mod zones;

use docmeleon_core::{Error, Limits, Losses};
use docmeleon_text::Document;

pub use file::{File, is_nisus};
pub use numbers::Variable;
pub use parts::{
    Band, Look, Mark, NamedLook, PageLayout, Parts, Placed, Restart, Ruler, RulerTab, Spacing, Story,
};
pub use read::read;

/// Reads the document in the bytes of a file, and says what of it the document does not have.
pub fn open(data: &[u8], limits: &Limits) -> Result<(Document, Losses), Error> {
    read(&File::parse(data)?, limits)
}
