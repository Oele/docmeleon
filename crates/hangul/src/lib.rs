//! Reads the documents of Hangul (한/글), the word processor of Hancom, with the ending .hwp.
//!
//! There are two formats. Up to version 3 a file is one stretch of bytes, with characters of its own; from version 5 on, which
//! came with Hangul 2002, it is an OLE file. [`File`] is the first layer and says which it is; [`read`] makes a document of it and
//! says what was lost.
//!
//! # Hancom's condition
//!
//! Hancom has published how these files are made up, and asks that a product that was made with that says so. This crate was:
//!
//! > 본 제품은 한글과컴퓨터의 ᄒᆞᆫ글 문서 파일(.hwp) 공개 문서를 참고하여 개발하였습니다.
//!
//! This product was developed with reference to the published documents on Hancom's Hangul document file (.hwp).
//!
//! Who makes a product with this crate has to show the sentence too: in its interface, its manual, its help and its source, as far
//! as it has them. [`NOTICE`] is that sentence, and [`NOTICE_IN_ENGLISH`] what it means.

mod bytes;
mod file;
mod five;
mod flow;
mod grid;
mod kit;
mod looks;
mod numbers;
mod pages;
mod signs;
mod three;

use docmeleon_core::{Error, Limits, Losses};
use docmeleon_text::Document;

pub use file::{File, Version, is_hangul};

/// The sentence that Hancom asks of products that were made with its description of the format, word for word.
pub const NOTICE: &str = "본 제품은 한글과컴퓨터의 ᄒᆞᆫ글 문서 파일(.hwp) 공개 문서를 참고하여 개발하였습니다.";

/// What [`NOTICE`] says, in English. It does not take its place.
pub const NOTICE_IN_ENGLISH: &str = "This product was developed with reference to the published documents on Hancom's Hangul document file (.hwp).";

/// Reads the document in a file, and says what of it the document does not have.
pub fn read(file: &File<'_>, limits: &Limits) -> Result<(Document, Losses), Error> {
    if file.is_ole() { five::read(file, limits) } else { three::read(file, limits) }
}

/// Reads the document in the bytes of a file, and says what of it the document does not have.
pub fn open(data: &[u8], limits: &Limits) -> Result<(Document, Losses), Error> {
    read(&File::parse(data, limits)?, limits)
}
