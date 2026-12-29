//! Reads the text documents of ClarisWorks 1 to 5 and AppleWorks 5 and 6 for the Macintosh, of 1991 to 2004. Their drawings,
//! paintings, spreadsheets, databases and presentations are known by [`File::kind`] and are not read.
//!
//! [`File`] is the first layer: a file with its parts. [`read`] makes a document of it and says what was lost. The format was
//! never described by who made it: what the bytes mean was found in documents of the time.

mod bytes;
mod colors;
mod file;
mod group;
mod looks;
mod read;
mod text;

pub use file::{Content, File, Kind, PageSetup, Parts, Set, Summary, Version, is_clarisworks};
pub use group::{Cell, Frame, Painting, Place};
pub use looks::{Font, Look, Ruler, Style, Styles, Tab};
pub use read::read;
pub use text::{Column, Run, SectionLook, Text, Token};

use docmeleon_core::{Error, Limits, Losses};
use docmeleon_text::Document;

/// Reads the document in the bytes of a file: those of its data fork.
pub fn open(data: &[u8], limits: &Limits) -> Result<(Document, Losses), Error> {
    read(&File::parse(data)?, limits)
}
