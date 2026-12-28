//! Reads and writes the documents of Windows Write (.wri), the word processor that came with Windows 1.0 to 3.11.
//!
//! [`File`] is the first layer: a file with its text and what holds for each stretch of it. [`read`] makes a document of it
//! and [`write()`] a file of a document; both say what was lost. The format is described in Microsoft's own words on the
//! binary file format of Write.

use docmeleon_core::{Error, Limits, Losses};
use docmeleon_text::Document;

mod file;
mod object;
mod read;
mod write;

pub use file::{Alignment, Band, File, Font, Look, Paper, Parts, Ruler, Stop, is_write};
pub use read::read;
pub use write::write;

/// The bytes that stand for something else than a letter.
mod byte {
    /// In a header or a footer: the number of the page.
    pub(crate) const PAGE_NUMBER: u8 = 1;
    pub(crate) const TAB: u8 = b'\t';
    /// A new line in the same paragraph. Write itself has none, but Word leaves its own in the files that it makes.
    pub(crate) const LINE: u8 = 0x0b;
    /// The next paragraph starts a page.
    pub(crate) const PAGE_BREAK: u8 = 0x0c;
    /// Where a word may be parted.
    pub(crate) const SOFT_HYPHEN: u8 = 0x1f;
}

/// Opens a document from the bytes of a file.
pub fn open(data: &[u8], limits: &Limits) -> Result<(Document, Losses), Error> {
    read(&File::parse(data)?, limits)
}

/// The bytes of a file with a document, for the Write of Windows 3.1, or for that of 3.0 too if no picture in it needs 3.1.
pub fn save(document: &Document, limits: &Limits) -> Result<(Vec<u8>, Losses), Error> {
    write(document, limits).map(|(file, losses)| (file.to_bytes(), losses))
}

/// The name of the format, for what is its own in a document.
pub(crate) const NAME: &str = "write";
