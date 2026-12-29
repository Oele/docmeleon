//! Reads the word processor documents of AppleWorks for the Apple II, versions 1 to 5 (1984 to 1994), which are also those of
//! /// E-Z Pieces for the Apple III. The disk calls them `AWP`, files of type 1A.
//!
//! The programs of that name for the Macintosh and Windows are others: they came from ClarisWorks and have files of another kind.
//!
//! [`File`] is the first layer: the bytes of a file, which are a head and a record for each line; [`read`] makes a document of it and
//! says what was lost. Apple published what the records are.

mod file;
mod letters;
mod options;
mod read;

use docmeleon_core::{Error, Limits, Losses};
use docmeleon_text::Document;

pub use file::{File, is_appleworks};
pub use read::read;

/// Reads the document in the bytes of a file, and says what of it the document does not have.
pub fn open(data: &[u8], limits: &Limits) -> Result<(Document, Losses), Error> {
    read(&File::parse(data)?, limits)
}
