//! Reads documents of GeoWrite, the word processor of GeoWorks Ensemble and of the systems that came after it on PC/GEOS: New
//! Deal Office and Breadbox Ensemble. [`commodore`] is about geoWrite of GEOS for the Commodore 64, which has another format.
//!
//! PC/GEOS keeps every document as a small memory of its own: blocks with a number, chunks in them, and arrays in or over
//! these. [`File`] is the first layer, the head of a file and its blocks; [`read`] makes a document of them and says what was
//! lost.

mod bitmap;
mod blocks;
mod boxes;
pub mod commodore;
mod dates;
mod file;
mod flow;
mod fonts;
mod letters;
mod looks;
mod old;
mod pages;
mod read;
mod story;

use docmeleon_core::{Error, Limits, Losses};
use docmeleon_text::Document;

pub use file::{File, Kind};
pub use read::read;

/// Whether a file is a document of GeoWrite, or one of the programs that came with it: on PC/GEOS, or on the Commodore 64.
pub fn is_geowrite(data: &[u8]) -> bool {
    Kind::of(data).is_some() || commodore::Kind::of(data).is_some()
}

/// Reads the document in the bytes of a file, and says what of it the document does not have.
pub fn open(data: &[u8], limits: &Limits) -> Result<(Document, Losses), Error> {
    if commodore::Kind::of(data).is_some() {
        return commodore::read(&commodore::File::parse(data)?, limits);
    }
    read(&File::parse(data)?, limits)
}
