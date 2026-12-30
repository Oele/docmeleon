//! Reads and writes text documents in OpenDocument, the format of LibreOffice, OpenOffice and others: .odt, .ott and .fodt. A document
//! is written as .odt. The format of OpenOffice 1 that came before it (.sxw) is read as well.
//!
//! [`File`] is the first layer: a file and its parts. [`read`] makes a document of it and [`write()`] a file of a document; both say
//! what was lost. The format is described in the standard of OASIS, *Open Document Format for Office Applications* 1.3.

mod field;
mod file;
mod first;
mod layout;
mod names;
mod picture;
mod read;
mod units;
mod write;

pub use file::{Edition, File, Form, Part, is_odt, is_sxw};
pub use read::read;
pub use write::write;

use docmeleon_core::{Error, Length, Limits, Losses};
use docmeleon_text::{Border, BorderKind, Document};

/// Reads the document in the bytes of a file.
pub fn open(data: &[u8], limits: &Limits) -> Result<(Document, Losses), Error> {
    read(&File::parse(data, limits)?, limits)
}

/// Makes the bytes of a file with a document.
pub fn save(document: &Document, limits: &Limits) -> Result<(Vec<u8>, Losses), Error> {
    let (file, losses) = write(document, limits)?;
    Ok((file.to_bytes(), losses))
}

/// The short name of the format, for what only it has.
pub(crate) const NAME: &str = "odt";

/// How much room a line takes: a double one is two lines, and as much again between them.
fn thickness(border: &Border) -> Length {
    if border.kind == BorderKind::Double { border.width.scaled(3, 1) } else { border.width }
}
