//! Reads the documents of Quill, the word processor that came with the Sinclair QL, and of the program of that name for DOS.
//!
//! [`File`] is the first layer: the bytes, and which kind of computer wrote them. [`read`] makes a document of them and says what
//! was lost.

mod file;
mod letters;
mod pages;
mod read;

pub use file::{File, is_quill};
pub use read::{open, read};
