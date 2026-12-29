//! The files of WordPerfect 2 and 3 for the Macintosh. They can be read, and not written.
//!
//! Such a file starts as all of WordPerfect Corporation's do. What pictures, the page setup and the like are in are the resources
//! of a Macintosh file, that stand before the text. The text has codes in it as those of WordPerfect 5 have, but others, which
//! [`codes`] gives; its measures are in points. No description of the format has been found: this was worked out from files.

use docmeleon_core::{Error, Limits, Losses};
use docmeleon_text::Document;

mod codes;
mod file;
mod read;

pub use codes::{Code, Codes, codes};
pub use docmeleon_packing::mac_resources::Resource;
pub use file::{File, Parts, is_wordperfect};
pub use read::read;

/// Opens a document from the bytes of a file.
pub fn open(data: &[u8], limits: &Limits) -> Result<(Document, Losses), Error> {
    read(&File::parse(data)?, limits)
}
