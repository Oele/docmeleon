//! Reads the documents of Protext, the word processor of Arnor for the Amstrad CPC and PCW, the Atari ST, the Amiga and the PC.
//!
//! A file is a text with codes in it: for the ends of lines that the program made, for how letters look, and for spaces that only
//! fill a line. Lines that begin with `>` are commands or rulers. From version 6 on there is a head with the paper, the styles and the
//! settings. [`File`] is the first layer; [`read`] makes a document of it, in which paragraphs run on, and says what was lost.
//! The reader was developed from saved files, the program's help and demo instructions, and an Amstrad CPC character table.

mod commands;
mod file;
mod letters;
mod looks;
mod pages;
mod paragraphs;
mod read;

use docmeleon_core::{Error, Limits, Losses};
use docmeleon_text::Document;

pub use file::{Area, Codes, File, Machine, Paper, Parts, has_header, is_protext};
pub use read::read;

/// Reads the document in the bytes of a file, and says what of it the document does not have.
pub fn open(data: &[u8], limits: &Limits) -> Result<(Document, Losses), Error> {
    read(&File::parse(data)?, limits)
}
