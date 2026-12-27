//! What many old document formats share: their character sets and WordPerfect's own characters, Microsoft's numbers for
//! languages, the fonts and the print records of the classic Macintosh, and the ZIP files with XML of today's formats, and the
//! fonts, bitmaps and objects of the first Windows. Wrappers such as MacBinary follow with the formats that need them.

pub mod bitmap;
pub mod charset;
pub mod checksum;
pub mod language;
pub mod mac_font;
pub mod ole1;
pub mod print_record;
pub mod said_pages;
pub mod windows_font;
pub mod wordperfect;
pub mod xml;
pub mod zip;
