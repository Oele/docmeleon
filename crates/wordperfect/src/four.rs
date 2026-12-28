//! The files of WordPerfect 4.0 to 4.2, for DOS. They can be read, and not written.
//!
//! Such a file is only a text with codes in it, which [`codes`] gives, and nothing in it says what it is. What holds where no code
//! says anything is not in it either. Places in a line are counted in characters and places on a page in half lines. The format is
//! described in a paper of WordPerfect Corporation's of 1986.

use docmeleon_core::{Error, Limits, Losses};
use docmeleon_text::Document;

mod codes;
mod file;
mod read;

pub use codes::{Code, Codes, codes};
pub use file::{File, is_wordperfect};
pub use read::read;

/// Opens a document from the bytes of a file.
pub fn open(data: &[u8], limits: &Limits) -> Result<(Document, Losses), Error> {
    read(&File::parse(data)?, limits)
}
