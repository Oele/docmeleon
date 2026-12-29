//! Reads the documents of MacWrite II, Claris' word processor of 1989 for the Macintosh. It shares its name with MacWrite 1 to 5, and nothing
//! of their format.
//!
//! [`File`] is the first layer: a file with its parts, byte for byte. [`read`] makes a document of it, and says what was lost.
//! There is no open description of the format; what the bytes mean was found by looking at documents of the time.

mod file;
mod read;

pub use file::{
    File, Font, Frame, Look, Page, Parts, Picture, Room, Ruler, Sign, Story, Style, Tab, is_macwrite2,
};
pub use read::read;

use docmeleon_core::{Error, Limits, Losses};
use docmeleon_text::Document;

/// Reads the document in the bytes of a file: those of its data fork.
pub fn open(data: &[u8], limits: &Limits) -> Result<(Document, Losses), Error> {
    read(&File::parse(data)?, limits)
}
