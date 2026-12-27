//! What many old document formats share: their character sets and WordPerfect's own characters, Microsoft's numbers for
//! languages, the fonts and the print records of the classic Macintosh, the OLE files of Office before 2007, and the ZIP files
//! with XML of today's formats. Wrappers such as MacBinary follow with the formats that need them.

pub mod charset;
pub mod checksum;
pub mod language;
pub mod mac_font;
pub mod ole;
pub mod print_record;
pub mod wordperfect;
pub mod xml;
pub mod zip;
