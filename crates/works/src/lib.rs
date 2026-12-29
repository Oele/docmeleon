//! Reads the text documents of Microsoft Works 1 to 4 for the Macintosh. Works for Windows and for DOS has other formats.
//!
//! [`File`] is the first layer: a file with its parts. [`read`] makes a document of it and says what was lost. Works also
//! made spreadsheets, databases and drawings. Those are known, and are refused with [`Error::NoText`].
//!
//! No description of these formats was found. What the bytes mean was worked out from documents of the time;
//! `docs/works.md` says how.

mod bytes;
mod chunks;
mod drawn;
mod file;
mod read;
mod records;

pub use file::{
    Content, File, Font, Kind, Look, Paragraph, Parts, Piece, Placed, Right, Ruler, Story, Tab, Thing,
    Version, is_works, kind,
};
pub use read::read;

use docmeleon_core::{Error, Limits, Losses};
use docmeleon_text::Document;

/// Reads the document in the bytes of a file: those of its data fork.
pub fn open(data: &[u8], limits: &Limits) -> Result<(Document, Losses), Error> {
    read(&File::parse(data)?, limits)
}
