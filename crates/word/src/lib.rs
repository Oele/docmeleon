//! What .doc and .docx have in common, the formats of Microsoft Word since 1997. Only for these two packages.

pub mod layout;

/// The name of what belongs to both formats, for what is their own in a document.
pub const NAME: &str = "word";
