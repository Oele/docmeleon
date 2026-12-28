//! What many old document formats share: their character sets and WordPerfect's own characters, Microsoft's numbers for
//! languages, the fonts and the print records of the classic Macintosh, the ZIP files with XML of today's formats, the fonts,
//! bitmaps and objects of the first Windows, and the OLE files of Office before 2007. Wrappers such as MacBinary follow with the
//! formats that need them.

pub mod bitmap;
pub mod charset;
pub mod checksum;
pub mod language;
pub mod mac_font;
pub mod ole;
pub mod ole1;
pub mod print_record;
pub mod said_pages;
pub mod signs;
pub mod windows_font;
pub mod wordperfect;
pub mod xml;
pub mod zip;
