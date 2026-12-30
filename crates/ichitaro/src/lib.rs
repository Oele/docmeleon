//! Reads the documents of Ichitaro, the Japanese word processor of JustSystems.
//!
//! There are two formats: that of versions 3 to 7, of the time of DOS and of the first Windows, a file of numbered parts whose text
//! is Shift JIS, and that of version 8 and later, an OLE file whose text is Unicode. [`File`] is the first layer; [`read`] makes a
//! document of it and says what was lost. There is no published description of them that we know of: they were worked out from
//! files.

mod bytes;
mod dos;
mod file;
mod grid;
mod looks;
mod model;
mod new;
mod old;
mod read;
mod streams;

use docmeleon_core::{Error, Limits, Losses};
use docmeleon_text::Document;

pub use file::{File, Version, is_ichitaro};
pub use read::read;

/// Reads the document in the bytes of a file, and says what of it the document does not have.
pub fn open(data: &[u8], limits: &Limits) -> Result<(Document, Losses), Error> {
    read(&File::parse(data)?, limits)
}
