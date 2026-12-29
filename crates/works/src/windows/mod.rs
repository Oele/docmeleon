//! The documents of Works 5 and later for Windows. What Works 2 to 4 wrote is another format: [`crate::pc`].
//!
//! `docs/works-windows.md` says what is known of it and how that was found.

mod block;
mod file;
mod read;

pub use block::{Block, Value};
pub use file::{
    Content, File, Font, Object, Paragraph, Parts, Piece, Shown, Source, Story, Style, Table, Version, Words,
    is_works, kind,
};
pub use read::read;

use docmeleon_core::{Error, Limits, Losses};
use docmeleon_text::Document;

/// Reads the document in the bytes of a file.
pub fn open(data: &[u8], limits: &Limits) -> Result<(Document, Losses), Error> {
    read(&File::parse(data)?, limits)
}
