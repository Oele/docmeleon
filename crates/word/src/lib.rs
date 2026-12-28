//! What .doc and .docx have in common, the formats of Microsoft Word since 1997. Only for these two packages.

pub mod layout;
pub mod write;

use docmeleon_core::{How, What};
use docmeleon_text::Block;

/// The name of what belongs to both formats, for what is their own in a document.
pub const NAME: &str = "word";

/// What is lost of what was read or written last, and has not been told yet.
pub type Lost = Vec<(What, How)>;

/// Whether a block shows anything.
pub fn shows(block: &Block) -> bool {
    match block {
        Block::Paragraph(p) => !p.is_empty(),
        Block::Table(_) => true,
    }
}
