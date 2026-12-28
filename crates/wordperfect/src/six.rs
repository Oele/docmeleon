//! The files of WordPerfect 6 and later, for DOS and Windows.
//!
//! They are quite others than those of WordPerfect 5. [`File`] is the first layer: a file with its packets and its text, whose codes
//! [`codes`] gives. The format is described in the Software Development Kit of WordPerfect Office.

use docmeleon_core::{Error, Limits, Losses};
use docmeleon_text::Document;

mod codes;
mod compound;
mod file;
mod packets;
mod read;
mod write;

pub use codes::{Code, Codes, Group, codes};
pub use file::{File, Packet, Parts, is_wordperfect};
pub use read::read;
pub use write::write;

/// Opens a document from the bytes of a file.
pub fn open(data: &[u8], limits: &Limits) -> Result<(Document, Losses), Error> {
    read(&File::parse(data)?, limits)
}

/// The bytes of a file with a document, that WordPerfect 6 and later can open.
pub fn save(document: &Document, limits: &Limits) -> Result<(Vec<u8>, Losses), Error> {
    write(document, limits).map(|(file, losses)| (file.to_bytes(), losses))
}
