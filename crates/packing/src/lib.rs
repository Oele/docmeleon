//! What many old document formats share: their character sets and WordPerfect's own characters, Microsoft's numbers for
//! languages, the fonts and the print records of the classic Macintosh, the ZIP files with XML of today's formats and the lengths and bytes in them, the fonts,
//! bitmaps and objects of the first Windows, the OLE files of Office before 2007, the chunks of IFF files for the Amiga, and the wrappers in which files of a classic
//! Macintosh travelled, such as MacBinary.

pub mod amiga;
pub mod base64;
pub mod bitmap;
pub mod charset;
pub mod checksum;
pub mod font_name;
pub mod iff;
pub mod language;
pub mod mac_file;
pub mod mac_font;
pub mod mac_resources;
mod mac_sets;
pub mod ole;
pub mod ole1;
pub mod print_record;
pub mod said_pages;
pub mod signs;
pub mod units;
pub mod windows_font;
pub mod wordperfect;
pub mod xml;
pub mod zip;
