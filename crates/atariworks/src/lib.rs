//! Reads the documents of Atari Works, a word processor, spreadsheet and database in one program for the Atari ST, TT and Falcon.
//!
//! A file has a head, then a list for each of the lines, paragraphs, pictures and notes, then the text, and last the fonts. [`File`] is
//! the first layer; [`read`] makes a document of it and says what was lost. There is no published description of the format that we know
//! of: it was worked out from files.

mod file;
mod read;

use docmeleon_core::{Error, Limits, Losses};
use docmeleon_text::Document;

pub use file::{Band, File, Font, Look, MergeField, Object, Paragraph, Parts, Piece, is_atari_works, pieces};
pub use read::read;

/// Reads the document in the bytes of a file, and says what of it the document does not have.
pub fn open(data: &[u8], limits: &Limits) -> Result<(Document, Losses), Error> {
    read(&File::parse(data)?, limits)
}
