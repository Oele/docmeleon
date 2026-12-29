//! Reads and writes the documents of Microsoft Word for DOS, versions 1 to 6, and reads those of Word 1 for the Macintosh and of
//! Microsoft Write for the Atari ST, which have nearly the same format.
//!
//! [`File`] is the first layer: a file with its text and what holds for each stretch of it. [`read`] makes a document of it
//! and [`write()`] a file of a document; both say what was lost. The format is described in Microsoft's own words of 1989; what
//! is another way round in the other two was worked out from files.

use docmeleon_core::{Error, Limits, Losses};
use docmeleon_text::Document;

mod file;
mod names;
mod read;
mod write;

pub use file::{
    Alignment, Band, Bookmark, Capitals, Count, Division, File, Frame, FrameSides, Look, Note, PICTURE_HEAD,
    Parts, Place, Reference, Ruler, Stop, Summary, System, is_dos_word, is_mac_word,
};
pub use read::read;
pub use write::write;

/// The name of the format that is also written, as the front door has it.
pub const NAME: &str = "Word for DOS";

/// The bytes that stand for something else than a letter.
mod byte {
    pub(crate) const LINE: u8 = 0x0b;
    /// Also the mark at the end of a division.
    pub(crate) const PAGE_BREAK: u8 = 0x0c;
    pub(crate) const COLUMN_BREAK: u8 = 0x0e;
    pub(crate) const DASH: u8 = 0x0f;
    /// Where a word may be parted.
    pub(crate) const SOFT_HYPHEN: u8 = 0x1f;
    /// A hyphen that parts no word, or a line.
    pub(crate) const HARD_HYPHEN: u8 = 0xc4;

    // With a look that says so:
    pub(crate) const PAGE_NUMBER: u8 = 1;
    pub(crate) const DATE: u8 = 2;
    pub(crate) const TIME: u8 = 3;
    /// The number of a remark.
    pub(crate) const REMARK: u8 = 4;
    /// The number of a footnote.
    pub(crate) const NOTE: u8 = 5;
    /// A number that Word counts.
    pub(crate) const COUNT: u8 = 7;
    /// A number from somewhere else.
    pub(crate) const REFERENCE: u8 = 8;
    /// The number of the next page.
    pub(crate) const NEXT_PAGE: u8 = 9;
}

/// Opens a document from the bytes of a file.
pub fn open(data: &[u8], limits: &Limits) -> Result<(Document, Losses), Error> {
    read(&File::parse(data)?, limits)
}

/// The bytes of a file for a document, and what of it is not in the file.
pub fn save(document: &Document, limits: &Limits) -> Result<(Vec<u8>, Losses), Error> {
    let (file, losses) = write(document, limits)?;
    Ok((file.to_bytes().to_vec(), losses))
}
