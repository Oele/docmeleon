//! Reads and writes RTF.
//!
//! [`File`] is the first layer: the file's groups, control words and text, each with the bytes it was written with.
//! [`read`] makes a document of it and [`write()`] a file of a document; both say what was lost.

mod file;
mod kept;
mod numbers;
mod read;
mod symbol;
mod write;

pub use file::{File, Kind, Token, is_rtf};
pub use read::read;
pub use write::write;

use docmeleon_core::{Error, Limits, Losses};
use docmeleon_text::{Document, LabelEnd, Level, NumberKind};

/// How many levels a list has in Word.
const MOST_LEVELS: usize = 9;

/// The numbers of lists that we write are this far apart. Those between are of copies that begin with other numbers. The number
/// of the template of all these is that of the list, divided by this.
const COPIES: i32 = 1 << 16;

/// A level that is none, to fill a list up with. In Word it has one level or nine.
fn filler() -> Level {
    Level { kind: NumberKind::None, after: LabelEnd::Nothing, ..Level::default() }
}

/// This format's name, for what belongs to it only.
const NAME: &str = "rtf";

/// Reads the document in the bytes of a file.
pub fn open(data: &[u8], limits: &Limits) -> Result<(Document, Losses), Error> {
    read(&File::parse(data, limits)?, limits)
}

/// Writes a document as the bytes of a file.
pub fn save(document: &Document, limits: &Limits) -> Result<(Vec<u8>, Losses), Error> {
    let (file, losses) = write(document, limits)?;
    Ok((file.to_bytes(), losses))
}
