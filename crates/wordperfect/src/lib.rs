//! Reads and writes the documents of WordPerfect 5.0 and 5.1, the word processor for DOS of 1988 and 1989, and of the versions for Unix and
//! Windows that have the same files.
//!
//! [`File`] is the first layer: a file with its packets and its text, whose codes [`codes`] gives. The format is described in
//! WordPerfect Corporation's Developer's Toolkit for PC Products.
//!
//! The files of WordPerfect 6 and later are others, and so are those of WordPerfect 4 and of WordPerfect for the Macintosh: [`six`] reads
//! and writes the first, and [`four`] and [`mac`] read the last.

use docmeleon_core::{Error, Limits, Losses};
use docmeleon_text::Document;

mod build;
mod codes;
mod file;
pub mod four;
mod grid;
mod looks;
pub mod mac;
mod packets;
mod read;
pub mod six;
mod write;

pub use codes::{Code, Codes, MOST_DATA, codes};
pub use file::{File, Packet, Parts, Version, version};
pub use packets::{Font, Style, Summary};
pub use read::read;
pub use write::write;

/// Opens a document from the bytes of a file.
pub fn open(data: &[u8], limits: &Limits) -> Result<(Document, Losses), Error> {
    read(&File::parse(data)?, limits)
}

/// The bytes of a file of WordPerfect 5.1 with a document.
pub fn save(document: &Document, limits: &Limits) -> Result<(Vec<u8>, Losses), Error> {
    write(document, limits).map(|(file, losses)| (file.to_bytes(), losses))
}

/// The name of the format, for what is its own in a document.
pub(crate) const NAME: &str = "wordperfect";

/// How a file with a picture of WordPerfect starts. A document has the picture without this.
const WPG_HEAD: [u8; 16] = [0xff, b'W', b'P', b'C', 16, 0, 0, 0, 1, 22, 1, 0, 0, 0, 0, 0];
