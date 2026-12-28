//! Reads the documents of WriteNow, T/Maker's word processor for the Macintosh of 1985 to 1996, of versions 1 to 4, and writes those of
//! WriteNow 4 and 2.2.
//!
//! [`File`] is the first layer: a file with its parts. [`read`] makes a document of it and [`write()`] a file of a document; both say what
//! was lost. What the bytes mean was found by saving documents that differ in one thing and comparing them, for WriteThen, whose
//! description this rests on.

mod file;
mod items;
mod old;
mod places;
mod read;
mod records;
mod style;
mod write;

use docmeleon_core::{Error, Limits, Losses};
use docmeleon_text::Document;

pub use file::{Color, File, Font, Pages, Parts, Says, Setup, Start, Style, Text, Version, says, version};
pub use items::{Alignment, Cell, Item, Look, Placed, Ruler, Space, Tab, TabKind};
pub use read::read;
pub use style::STYLES;
pub use write::write;

/// Opens a document from the bytes of a file.
pub fn open(data: &[u8], limits: &Limits) -> Result<(Document, Losses), Error> {
    read(&File::parse(data)?, limits)
}

/// The bytes of a file with a document: of WriteNow 4, or of WriteNow 2.2 for [`Version::Old`].
pub fn save(document: &Document, version: Version, limits: &Limits) -> Result<(Vec<u8>, Losses), Error> {
    write(document, version, limits).map(|(file, losses)| (file.to_bytes(), losses))
}

/// The name of the format, for what is its own in a document.
pub(crate) const NAME: &str = "writenow";
