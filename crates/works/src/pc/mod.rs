//! The documents of Works 1 to 3 for DOS, and of Works 2, 3 and 4 for Windows, which are one format. That of the later ones
//! for Windows is another: [`crate`].
//!
//! `docs/works-windows.md` says what is known of it and how that was found.

mod file;
mod looks;
mod read;

pub use file::{Band, Content, File, Font, Object, Paragraph, Parts, Piece, Version, is_works, kind};
pub use looks::{Look, Stand, Tab};
pub use read::read;

use docmeleon_core::{Error, Limits, Losses};
use docmeleon_text::Document;

/// Reads the document in the bytes of a file.
pub fn open(data: &[u8], limits: &Limits) -> Result<(Document, Losses), Error> {
    read(&File::parse(data)?, limits)
}
