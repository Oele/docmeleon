//! Reads the documents of MacWrite Pro, Claris' word processor of 1993 for the Macintosh and the last with that name.
//!
//! [`File`] is the first layer: a file with its parts, byte for byte. [`read`] makes a document of it, and says what was lost.
//! There is no open description of the format; what the bytes mean was found by looking at documents of the time.

mod chars;
mod file;
mod paras;
mod read;
mod tables;

pub use file::{
    Cell, Edge, File, Font, Frame, Look, Page, Parts, Picture, Room, Ruler, Section, Shows, Sign, Story,
    Style, Tab, is_macwritepro,
};
pub use read::read;

use docmeleon_core::{Error, Limits, Losses};
use docmeleon_text::Document;

/// Reads the document in the bytes of a file: those of its data fork.
pub fn open(data: &[u8], limits: &Limits) -> Result<(Document, Losses), Error> {
    read(&File::parse(data)?, limits)
}
