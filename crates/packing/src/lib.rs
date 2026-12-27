//! What many old document formats share: their character sets and WordPerfect's own characters, Microsoft's numbers for
//! languages, and the fonts and the print records of the classic Macintosh. Wrappers such as MacBinary follow with the formats
//! that need them.

pub mod charset;
pub mod language;
pub mod mac_font;
pub mod print_record;
pub mod wordperfect;
