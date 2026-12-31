//! Reads and writes the documents of word processors.
//!
//! [`open`] finds out by itself what format a file is in, and gives the document with a list of what the file has and the
//! document has not. [`save`] writes a document in a format, with a list of what that format has no place for. Nothing is
//! lost without a word.
//!
//! ```
//! # #[cfg(feature = "rtf")] {
//! use docmeleon::{Format, Limits, open, save};
//!
//! let opened = open(br"{\rtf1 Hello, {\b world}!\par}", &Limits::default())?;
//! assert_eq!(opened.format, Format::Rtf);
//! assert!(opened.losses.is_empty());
//! let saved = save(&opened.document, Format::Rtf, &Limits::default())?;
//! assert!(saved.data.starts_with(b"{\\rtf1"));
//! # }
//! # Ok::<(), docmeleon::Error>(())
//! ```
//!
//! Each format is a feature of this package, and so is `pictures`, for `convert_pictures`. All are on unless that is changed, but
//! for `hangul`: Hancom, that published how those files are made up, asks for a sentence in every product that was made with that.

#[cfg(feature = "pictures")]
mod convert;

use std::borrow::Cow;

#[cfg(feature = "pictures")]
pub use convert::convert_pictures;
#[cfg(feature = "abiword")]
pub use docmeleon_abiword as abiword;
#[cfg(feature = "amipro")]
pub use docmeleon_amipro as amipro;
#[cfg(feature = "appleworks")]
pub use docmeleon_appleworks as appleworks;
#[cfg(feature = "appleworksgs")]
pub use docmeleon_appleworksgs as appleworksgs;
#[cfg(feature = "applix")]
pub use docmeleon_applix as applix;
#[cfg(feature = "atariworks")]
pub use docmeleon_atariworks as atariworks;
#[cfg(feature = "chiwriter")]
pub use docmeleon_chiwriter as chiwriter;
#[cfg(feature = "clarisworks")]
pub use docmeleon_clarisworks as clarisworks;
#[cfg(feature = "clearlook")]
pub use docmeleon_clearlook as clearlook;
pub use docmeleon_core as core;
use docmeleon_core::{Budget, How, Place, What};
pub use docmeleon_core::{Error, Limits, Losses};
#[cfg(feature = "dagesh")]
pub use docmeleon_dagesh as dagesh;
#[cfg(feature = "dca")]
pub use docmeleon_dca as dca;
#[cfg(feature = "describe")]
pub use docmeleon_describe as describe;
#[cfg(feature = "deskmate")]
pub use docmeleon_deskmate as deskmate;
#[cfg(feature = "doc")]
pub use docmeleon_doc as doc;
#[cfg(feature = "docx")]
pub use docmeleon_docx as docx;
#[cfg(feature = "dosword")]
pub use docmeleon_dosword as dosword;
#[cfg(feature = "finalwriter")]
pub use docmeleon_finalwriter as finalwriter;
#[cfg(feature = "firstword")]
pub use docmeleon_firstword as firstword;
#[cfg(feature = "framework")]
pub use docmeleon_framework as framework;
#[cfg(feature = "fullwrite")]
pub use docmeleon_fullwrite as fullwrite;
#[cfg(feature = "geowrite")]
pub use docmeleon_geowrite as geowrite;
#[cfg(feature = "hangul")]
pub use docmeleon_hangul as hangul;
#[cfg(feature = "ibmworks")]
pub use docmeleon_ibmworks as ibmworks;
#[cfg(feature = "ichitaro")]
pub use docmeleon_ichitaro as ichitaro;
#[cfg(feature = "justwrite")]
pub use docmeleon_justwrite as justwrite;
#[cfg(feature = "kindwords")]
pub use docmeleon_kindwords as kindwords;
#[cfg(feature = "macwrite")]
pub use docmeleon_macwrite as macwrite;
#[cfg(feature = "macwrite2")]
pub use docmeleon_macwrite2 as macwrite2;
#[cfg(feature = "macwritepro")]
pub use docmeleon_macwritepro as macwritepro;
#[cfg(feature = "nisus")]
pub use docmeleon_nisus as nisus;
#[cfg(feature = "odt")]
pub use docmeleon_odt as odt;
use docmeleon_packing::mac_file::{self, DataFork};
#[cfg(feature = "paige")]
pub use docmeleon_paige as paige;
#[cfg(feature = "papyrus")]
pub use docmeleon_papyrus as papyrus;
#[cfg(feature = "pfswrite")]
pub use docmeleon_pfswrite as pfswrite;
#[cfg(feature = "pictures")]
pub use docmeleon_pictures as pictures;
#[cfg(feature = "pocketword")]
pub use docmeleon_pocketword as pocketword;
#[cfg(feature = "protext")]
pub use docmeleon_protext as protext;
#[cfg(feature = "prowrite")]
pub use docmeleon_prowrite as prowrite;
#[cfg(feature = "psion")]
pub use docmeleon_psion as psion;
#[cfg(feature = "quill")]
pub use docmeleon_quill as quill;
#[cfg(feature = "rtf")]
pub use docmeleon_rtf as rtf;
#[cfg(feature = "signum")]
pub use docmeleon_signum as signum;
#[cfg(feature = "simpletext")]
pub use docmeleon_simpletext as simpletext;
#[cfg(feature = "starwriter")]
pub use docmeleon_starwriter as starwriter;
#[cfg(feature = "stwriter")]
pub use docmeleon_stwriter as stwriter;
#[cfg(feature = "tempusword")]
pub use docmeleon_tempusword as tempusword;
pub use docmeleon_text as text;
pub use docmeleon_text::Document;
use docmeleon_text::PictureKind;
#[cfg(feature = "text602")]
pub use docmeleon_text602 as text602;
#[cfg(feature = "textmaker")]
pub use docmeleon_textmaker as textmaker;
#[cfg(feature = "wordperfect")]
pub use docmeleon_wordperfect as wordperfect;
#[cfg(feature = "wordpro")]
pub use docmeleon_wordpro as wordpro;
#[cfg(feature = "wordstar")]
pub use docmeleon_wordstar as wordstar;
#[cfg(feature = "wordstar2000")]
pub use docmeleon_wordstar2000 as wordstar2000;
#[cfg(feature = "wordstarwindows")]
pub use docmeleon_wordstarwindows as wordstarwindows;
#[cfg(feature = "wordworth")]
pub use docmeleon_wordworth as wordworth;
#[cfg(feature = "works")]
pub use docmeleon_works as works;
#[cfg(feature = "write")]
pub use docmeleon_write as write;
#[cfg(feature = "writenow")]
pub use docmeleon_writenow as writenow;

/// The formats this library knows.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[non_exhaustive]
pub enum Format {
    /// Word's .doc, of Word 97 to 2003.
    #[cfg(feature = "doc")]
    Doc,
    /// Word's .doc, of Word 6 and 95, which can be read only.
    #[cfg(feature = "doc")]
    Word6,
    /// Word for Windows, versions 1 and 2, which can be read only.
    #[cfg(feature = "doc")]
    Word2,
    /// Word for the Macintosh, versions 3 to 5, which can be read only.
    #[cfg(feature = "doc")]
    MacWord,
    /// Word's .docx, which Word 2007 and later have. What is saved is as Word 2013 and later have it.
    #[cfg(feature = "docx")]
    Docx,
    /// The XML of Word 2003, from which .docx was made; it is read only.
    #[cfg(feature = "docx")]
    Word2003,
    /// ClarisWorks, and AppleWorks 5 and 6, whose documents with text can be read only.
    #[cfg(feature = "clarisworks")]
    ClarisWorks,
    /// Ami Pro, versions 1 to 3, which can be read only.
    #[cfg(feature = "amipro")]
    AmiPro,
    /// AppleWorks for the Apple II, versions 1 to 5, and III E-Z Pieces; they are read only. The program of that name for the Macintosh
    /// is that of `ClarisWorks`.
    #[cfg(feature = "appleworks")]
    AppleWorks,
    /// StarWriter 2, and StarWriter in StarOffice 3 to 5, which can be read only.
    #[cfg(feature = "starwriter")]
    StarWriter,
    /// Text602 for DOS, from Czechoslovakia; it is read only.
    #[cfg(feature = "text602")]
    Text602,
    /// PFS:Write, IBM Writing Assistant, Professional Write and First Choice for DOS.
    #[cfg(feature = "pfswrite")]
    PfsWrite,
    /// Lotus Word Pro 96 to 9.8, to read only.
    #[cfg(feature = "wordpro")]
    WordPro,
    /// ProWrite for the Amiga; it is read only.
    #[cfg(feature = "prowrite")]
    ProWrite,
    /// Wordworth for the Amiga and for Windows; it is read only.
    #[cfg(feature = "wordworth")]
    Wordworth,
    /// Final Writer and Final Copy for the Amiga; it is read only.
    #[cfg(feature = "finalwriter")]
    FinalWriter,
    /// KindWords for the Amiga, to read only.
    #[cfg(feature = "kindwords")]
    KindWords,
    /// Papyrus for the Atari, OS/2, Windows and the Mac; it is read only.
    #[cfg(feature = "papyrus")]
    Papyrus,
    /// AppleWorks GS; it is read only.
    #[cfg(feature = "appleworksgs")]
    AppleWorksGs,
    /// Applix Words, the word processor of Applixware for Unix and Linux: only to read.
    #[cfg(feature = "applix")]
    ApplixWords,
    /// Atari Works, for the Atari ST, TT and Falcon; it is read only.
    #[cfg(feature = "atariworks")]
    AtariWorks,
    /// WordStar 2000 for the IBM PC: only to read.
    #[cfg(feature = "wordstar2000")]
    WordStar2000,
    /// WordStar for Windows, which was called Legacy before: only to read.
    #[cfg(feature = "wordstarwindows")]
    WordStarWindows,
    /// Tempus Word for the Atari ST, to read only.
    #[cfg(feature = "tempusword")]
    TempusWord,
    /// A document of a program with the text engine Paige: America Online for the Macintosh, Panorama, Mariner Write.
    #[cfg(feature = "paige")]
    Paige,
    /// DeScribe, a word processor for OS/2 and Windows: only to read.
    #[cfg(feature = "describe")]
    DeScribe,
    /// IBM Works for OS/2, the word processor that came with OS/2 Warp: only to read.
    #[cfg(feature = "ibmworks")]
    IbmWorks,
    /// Framework II to IV for DOS, outlines with text, spreadsheets and databases in them: only to read.
    #[cfg(feature = "framework")]
    Framework,
    /// ChiWriter for DOS, texts with formulas: only to read.
    #[cfg(feature = "chiwriter")]
    ChiWriter,
    /// Pocket Word of Windows CE, to read only. Its newer files are RTF.
    #[cfg(feature = "pocketword")]
    PocketWord,
    /// Ichitaro of JustSystems, versions 3 to 12. Can only be read.
    #[cfg(feature = "ichitaro")]
    Ichitaro,
    /// Dagesh and Accent, the word processors for many languages of Kivun and Accent Software, to read only.
    #[cfg(feature = "dagesh")]
    Dagesh,
    /// JustWrite and Q&A Write, a word processor for Windows.
    #[cfg(feature = "justwrite")]
    JustWrite,
    /// ST Writer, the free word processor of Atari for the ST, to read only.
    #[cfg(feature = "stwriter")]
    StWriter,
    /// DeskMate, Tandy's programs for its computers with DOS: the documents of Text, to read only.
    #[cfg(feature = "deskmate")]
    DeskMate,
    /// Clearlook, a word processor for OS/2 of Clearlook Corp. and Sundial Systems, to read only.
    #[cfg(feature = "clearlook")]
    Clearlook,
    /// Protext for the Amstrad CPC and PCW, the Atari ST, the Amiga and the PC, by Arnor.
    #[cfg(feature = "protext")]
    Protext,
    /// Hangul, the word processor of Hancom: up to 97, and 2002 and later. Only to read. It is off unless it is asked for: Hancom
    /// asks that a product shows the sentence `docmeleon_hangul::NOTICE`.
    #[cfg(feature = "hangul")]
    Hangul,
    /// TextMaker's own documents and templates, up to 2010: only to read.
    #[cfg(feature = "textmaker")]
    TextMaker,
    /// Word on the pocket computers of Psion: the Series 3 and the Series 5, and those like them; it is read only.
    #[cfg(feature = "psion")]
    PsionWord,
    /// Quill for the Sinclair QL, and for DOS; it is read only.
    #[cfg(feature = "quill")]
    Quill,
    /// Word for DOS, versions 1 to 6. What is saved is of version 5.
    #[cfg(feature = "dosword")]
    DosWord,
    /// Word 1 for the Macintosh, and Microsoft Write for the Atari ST, which can be read only.
    #[cfg(feature = "dosword")]
    MacWord1,
    /// MacWrite, versions 1 to 5.
    #[cfg(feature = "macwrite")]
    MacWrite,
    /// MacWrite II, which can be read only.
    #[cfg(feature = "macwrite2")]
    MacWrite2,
    /// MacWrite Pro 1.0 and 1.5, which can be read only.
    #[cfg(feature = "macwritepro")]
    MacWritePro,
    /// FullWrite and FullWrite Professional for the Macintosh; they are read only.
    #[cfg(feature = "fullwrite")]
    FullWrite,
    /// 1st Word and 1st Word Plus, for the Atari ST and others; they are read only.
    #[cfg(feature = "firstword")]
    FirstWord,
    /// Signum! 1 and 2 for the Atari ST: only to read.
    #[cfg(feature = "signum")]
    Signum,
    /// AbiWord, for Linux, Windows and others. It is read only, also if it is packed (.zabw) or a template (.awt).
    #[cfg(feature = "abiword")]
    AbiWord,
    /// DCA/RFT, the revisable form in which DisplayWrite and other word processors of IBM gave their documents to each other; it is read only.
    #[cfg(feature = "dca")]
    Dca,
    /// GeoWrite of GeoWorks Ensemble, and geoWrite of GEOS for the Commodore 64. It can only be read.
    #[cfg(feature = "geowrite")]
    GeoWrite,
    /// OpenDocument text, which LibreOffice and OpenOffice have. Templates and files that are all one XML can be opened too.
    #[cfg(feature = "odt")]
    OpenDocument,
    /// Text documents of OpenOffice 1, StarOffice 6 and StarOffice 7, and their templates; they are read only.
    #[cfg(feature = "odt")]
    OpenOffice1,
    /// Rich Text Format, of all versions.
    #[cfg(feature = "rtf")]
    Rtf,
    /// Nisus and Nisus Writer for the Macintosh, in the wrapper of a Macintosh file; they are read only.
    #[cfg(feature = "nisus")]
    Nisus,
    /// SimpleText and TeachText for the Macintosh, in the wrapper of a Macintosh file; they are read only.
    #[cfg(feature = "simpletext")]
    SimpleText,
    /// Microsoft Works, versions 1 to 4 for the Macintosh, whose documents can be read only.
    #[cfg(feature = "works")]
    Works,
    /// Microsoft Works for DOS, and versions 2 to 4 for Windows, whose text documents can be read only.
    #[cfg(feature = "works")]
    PcWorks,
    /// Microsoft Works for Windows from version 5 on, whose text documents can be read only.
    #[cfg(feature = "works")]
    Works5,
    /// WordPerfect, versions 4.0 to 4.2, which can be read only.
    #[cfg(feature = "wordperfect")]
    WordPerfect4,
    /// WordPerfect for the Macintosh, versions 2 and 3, which can be read only.
    #[cfg(feature = "wordperfect")]
    MacWordPerfect,
    /// WordPerfect, versions 5.0 and 5.1. What is saved is of version 5.1.
    #[cfg(feature = "wordperfect")]
    WordPerfect5,
    /// WordPerfect, versions 6 and later. What is saved is for all of them.
    #[cfg(feature = "wordperfect")]
    WordPerfect6,
    /// WordStar, versions 3 to 7. What is saved is of version 5.5.
    #[cfg(feature = "wordstar")]
    WordStar,
    /// Write, of Windows 1.0 to 3.11. What is saved is for that of Windows 3.0 too if no picture in it needs a later one.
    #[cfg(feature = "write")]
    Write,
    /// WriteNow, versions 3 and 4. What is saved is of version 4.
    #[cfg(feature = "writenow")]
    WriteNow,
    /// WriteNow, versions 1 and 2. What is saved is of version 2.2.
    #[cfg(feature = "writenow")]
    WriteNow2,
}

/// How sure it is that a file is in a format.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Match {
    /// It is not.
    No,
    /// It may be, and nothing in it is against it. The format has no mark of its own.
    Maybe,
    /// It says so itself.
    Sure,
}

impl Format {
    /// All formats that are on.
    pub const ALL: &[Format] = &[
        #[cfg(feature = "doc")]
        Format::Doc,
        #[cfg(feature = "doc")]
        Format::Word6,
        #[cfg(feature = "doc")]
        Format::Word2,
        #[cfg(feature = "doc")]
        Format::MacWord,
        #[cfg(feature = "docx")]
        Format::Docx,
        #[cfg(feature = "docx")]
        Format::Word2003,
        #[cfg(feature = "clarisworks")]
        Format::ClarisWorks,
        #[cfg(feature = "amipro")]
        Format::AmiPro,
        #[cfg(feature = "appleworks")]
        Format::AppleWorks,
        #[cfg(feature = "starwriter")]
        Format::StarWriter,
        #[cfg(feature = "text602")]
        Format::Text602,
        #[cfg(feature = "pfswrite")]
        Format::PfsWrite,
        #[cfg(feature = "wordpro")]
        Format::WordPro,
        #[cfg(feature = "prowrite")]
        Format::ProWrite,
        #[cfg(feature = "wordworth")]
        Format::Wordworth,
        #[cfg(feature = "finalwriter")]
        Format::FinalWriter,
        #[cfg(feature = "kindwords")]
        Format::KindWords,
        #[cfg(feature = "papyrus")]
        Format::Papyrus,
        #[cfg(feature = "appleworksgs")]
        Format::AppleWorksGs,
        #[cfg(feature = "applix")]
        Format::ApplixWords,
        #[cfg(feature = "atariworks")]
        Format::AtariWorks,
        #[cfg(feature = "wordstar2000")]
        Format::WordStar2000,
        #[cfg(feature = "wordstarwindows")]
        Format::WordStarWindows,
        #[cfg(feature = "tempusword")]
        Format::TempusWord,
        #[cfg(feature = "paige")]
        Format::Paige,
        #[cfg(feature = "describe")]
        Format::DeScribe,
        #[cfg(feature = "ibmworks")]
        Format::IbmWorks,
        #[cfg(feature = "framework")]
        Format::Framework,
        #[cfg(feature = "chiwriter")]
        Format::ChiWriter,
        #[cfg(feature = "pocketword")]
        Format::PocketWord,
        #[cfg(feature = "ichitaro")]
        Format::Ichitaro,
        #[cfg(feature = "dagesh")]
        Format::Dagesh,
        #[cfg(feature = "justwrite")]
        Format::JustWrite,
        #[cfg(feature = "stwriter")]
        Format::StWriter,
        #[cfg(feature = "deskmate")]
        Format::DeskMate,
        #[cfg(feature = "clearlook")]
        Format::Clearlook,
        #[cfg(feature = "protext")]
        Format::Protext,
        #[cfg(feature = "hangul")]
        Format::Hangul,
        #[cfg(feature = "textmaker")]
        Format::TextMaker,
        #[cfg(feature = "psion")]
        Format::PsionWord,
        #[cfg(feature = "quill")]
        Format::Quill,
        #[cfg(feature = "dosword")]
        Format::DosWord,
        #[cfg(feature = "dosword")]
        Format::MacWord1,
        #[cfg(feature = "macwrite")]
        Format::MacWrite,
        #[cfg(feature = "macwrite2")]
        Format::MacWrite2,
        #[cfg(feature = "macwritepro")]
        Format::MacWritePro,
        #[cfg(feature = "fullwrite")]
        Format::FullWrite,
        #[cfg(feature = "firstword")]
        Format::FirstWord,
        #[cfg(feature = "signum")]
        Format::Signum,
        #[cfg(feature = "abiword")]
        Format::AbiWord,
        #[cfg(feature = "dca")]
        Format::Dca,
        #[cfg(feature = "geowrite")]
        Format::GeoWrite,
        #[cfg(feature = "odt")]
        Format::OpenDocument,
        #[cfg(feature = "odt")]
        Format::OpenOffice1,
        #[cfg(feature = "rtf")]
        Format::Rtf,
        #[cfg(feature = "nisus")]
        Format::Nisus,
        #[cfg(feature = "simpletext")]
        Format::SimpleText,
        #[cfg(feature = "works")]
        Format::Works,
        #[cfg(feature = "works")]
        Format::PcWorks,
        #[cfg(feature = "works")]
        Format::Works5,
        #[cfg(feature = "wordperfect")]
        Format::WordPerfect4,
        #[cfg(feature = "wordperfect")]
        Format::MacWordPerfect,
        #[cfg(feature = "wordperfect")]
        Format::WordPerfect5,
        #[cfg(feature = "wordperfect")]
        Format::WordPerfect6,
        #[cfg(feature = "wordstar")]
        Format::WordStar,
        #[cfg(feature = "write")]
        Format::Write,
        #[cfg(feature = "writenow")]
        Format::WriteNow,
        #[cfg(feature = "writenow")]
        Format::WriteNow2,
    ];

    /// The name to call it by.
    pub fn name(self) -> &'static str {
        match self {
            #[cfg(feature = "doc")]
            Format::Doc => "Word 97 to 2003",
            #[cfg(feature = "doc")]
            Format::Word6 => "Word 6 and 95",
            #[cfg(feature = "doc")]
            Format::Word2 => "Word 1 and 2 for Windows",
            #[cfg(feature = "doc")]
            Format::MacWord => "Word 3 to 5 for the Macintosh",
            #[cfg(feature = "docx")]
            Format::Docx => "Word 2007 and later",
            #[cfg(feature = "docx")]
            Format::Word2003 => "XML of Word 2003",
            #[cfg(feature = "clarisworks")]
            Format::ClarisWorks => "ClarisWorks and AppleWorks",
            #[cfg(feature = "amipro")]
            Format::AmiPro => "Ami Pro",
            #[cfg(feature = "appleworks")]
            Format::AppleWorks => "AppleWorks for the Apple II",
            #[cfg(feature = "starwriter")]
            Format::StarWriter => "StarWriter",
            #[cfg(feature = "text602")]
            Format::Text602 => "Text602",
            #[cfg(feature = "pfswrite")]
            Format::PfsWrite => "PFS:Write",
            #[cfg(feature = "wordpro")]
            Format::WordPro => "Word Pro",
            #[cfg(feature = "prowrite")]
            Format::ProWrite => "ProWrite",
            #[cfg(feature = "wordworth")]
            Format::Wordworth => "Wordworth",
            #[cfg(feature = "finalwriter")]
            Format::FinalWriter => "Final Writer",
            #[cfg(feature = "kindwords")]
            Format::KindWords => "KindWords",
            #[cfg(feature = "papyrus")]
            Format::Papyrus => "Papyrus",
            #[cfg(feature = "appleworksgs")]
            Format::AppleWorksGs => "AppleWorks GS",
            #[cfg(feature = "applix")]
            Format::ApplixWords => "Applix Words",
            #[cfg(feature = "atariworks")]
            Format::AtariWorks => "Atari Works",
            #[cfg(feature = "wordstar2000")]
            Format::WordStar2000 => "WordStar 2000",
            #[cfg(feature = "wordstarwindows")]
            Format::WordStarWindows => "WordStar for Windows",
            #[cfg(feature = "tempusword")]
            Format::TempusWord => "Tempus Word",
            #[cfg(feature = "paige")]
            Format::Paige => "Paige",
            #[cfg(feature = "describe")]
            Format::DeScribe => "DeScribe",
            #[cfg(feature = "ibmworks")]
            Format::IbmWorks => "IBM Works for OS/2",
            #[cfg(feature = "framework")]
            Format::Framework => "Framework",
            #[cfg(feature = "chiwriter")]
            Format::ChiWriter => "ChiWriter",
            #[cfg(feature = "pocketword")]
            Format::PocketWord => "Pocket Word",
            #[cfg(feature = "ichitaro")]
            Format::Ichitaro => "Ichitaro",
            #[cfg(feature = "dagesh")]
            Format::Dagesh => "Dagesh and Accent",
            #[cfg(feature = "justwrite")]
            Format::JustWrite => "JustWrite and Q&A Write for Windows",
            #[cfg(feature = "stwriter")]
            Format::StWriter => "ST Writer",
            #[cfg(feature = "deskmate")]
            Format::DeskMate => "DeskMate",
            #[cfg(feature = "clearlook")]
            Format::Clearlook => "Clearlook",
            #[cfg(feature = "protext")]
            Format::Protext => "Protext",
            #[cfg(feature = "hangul")]
            Format::Hangul => "Hangul",
            #[cfg(feature = "textmaker")]
            Format::TextMaker => "TextMaker",
            #[cfg(feature = "psion")]
            Format::PsionWord => "Psion Word",
            #[cfg(feature = "quill")]
            Format::Quill => "Quill",
            #[cfg(feature = "dosword")]
            Format::DosWord => "Word for DOS",
            #[cfg(feature = "dosword")]
            Format::MacWord1 => "Word 1 for the Macintosh",
            #[cfg(feature = "macwrite")]
            Format::MacWrite => "MacWrite 1 to 5",
            #[cfg(feature = "macwrite2")]
            Format::MacWrite2 => "MacWrite II",
            #[cfg(feature = "macwritepro")]
            Format::MacWritePro => "MacWrite Pro",
            #[cfg(feature = "fullwrite")]
            Format::FullWrite => "FullWrite",
            #[cfg(feature = "firstword")]
            Format::FirstWord => "1st Word",
            #[cfg(feature = "signum")]
            Format::Signum => "Signum!",
            #[cfg(feature = "abiword")]
            Format::AbiWord => "AbiWord",
            #[cfg(feature = "dca")]
            Format::Dca => "DCA/RFT",
            #[cfg(feature = "geowrite")]
            Format::GeoWrite => "GeoWrite",
            #[cfg(feature = "odt")]
            Format::OpenDocument => "OpenDocument text",
            #[cfg(feature = "odt")]
            Format::OpenOffice1 => "OpenOffice 1 text",
            #[cfg(feature = "rtf")]
            Format::Rtf => "Rich Text Format",
            #[cfg(feature = "nisus")]
            Format::Nisus => "Nisus and Nisus Writer",
            #[cfg(feature = "simpletext")]
            Format::SimpleText => "SimpleText and TeachText",
            #[cfg(feature = "works")]
            Format::Works => "Works for the Macintosh",
            #[cfg(feature = "works")]
            Format::PcWorks => "Works for DOS, and 2 to 4 for Windows",
            #[cfg(feature = "works")]
            Format::Works5 => "Works 5 and later for Windows",
            #[cfg(feature = "wordperfect")]
            Format::WordPerfect4 => "WordPerfect 4",
            #[cfg(feature = "wordperfect")]
            Format::MacWordPerfect => "WordPerfect 2 and 3 for the Macintosh",
            #[cfg(feature = "wordperfect")]
            Format::WordPerfect5 => "WordPerfect 5.0 and 5.1",
            #[cfg(feature = "wordperfect")]
            Format::WordPerfect6 => "WordPerfect 6 and later",
            #[cfg(feature = "wordstar")]
            Format::WordStar => "WordStar",
            #[cfg(feature = "write")]
            Format::Write => "Windows Write",
            #[cfg(feature = "writenow")]
            Format::WriteNow => "WriteNow 3 and 4",
            #[cfg(feature = "writenow")]
            Format::WriteNow2 => "WriteNow 1 and 2",
        }
    }

    /// How the names of its files end. It never decides what a file is.
    pub fn extension(self) -> &'static str {
        match self {
            #[cfg(feature = "doc")]
            Format::Doc | Format::Word6 | Format::Word2 | Format::MacWord => "doc",
            #[cfg(feature = "docx")]
            Format::Docx => "docx",
            #[cfg(feature = "docx")]
            Format::Word2003 => "xml",
            #[cfg(feature = "clarisworks")]
            Format::ClarisWorks => "cwk",
            #[cfg(feature = "amipro")]
            Format::AmiPro => "sam",
            #[cfg(feature = "appleworks")]
            Format::AppleWorks => "awp",
            #[cfg(feature = "starwriter")]
            Format::StarWriter => "sdw",
            #[cfg(feature = "text602")]
            Format::Text602 => "602",
            #[cfg(feature = "pfswrite")]
            Format::PfsWrite => "pfs",
            #[cfg(feature = "wordpro")]
            Format::WordPro => "lwp",
            #[cfg(feature = "prowrite")]
            Format::ProWrite => "pw",
            #[cfg(feature = "wordworth")]
            Format::Wordworth => "ww",
            #[cfg(feature = "finalwriter")]
            Format::FinalWriter => "fw",
            #[cfg(feature = "kindwords")]
            Format::KindWords => "kw",
            #[cfg(feature = "papyrus")]
            Format::Papyrus => "pap",
            #[cfg(feature = "appleworksgs")]
            Format::AppleWorksGs => "awgs",
            #[cfg(feature = "applix")]
            Format::ApplixWords => "aw",
            #[cfg(feature = "atariworks")]
            Format::AtariWorks => "stw",
            #[cfg(feature = "wordstar2000")]
            Format::WordStar2000 => "ws2",
            #[cfg(feature = "wordstarwindows")]
            Format::WordStarWindows => "wsd",
            #[cfg(feature = "tempusword")]
            Format::TempusWord => "twd",
            #[cfg(feature = "paige")]
            Format::Paige => "pgf",
            #[cfg(feature = "describe")]
            Format::DeScribe => "dwp",
            #[cfg(feature = "ibmworks")]
            Format::IbmWorks => "lwp",
            #[cfg(feature = "framework")]
            Format::Framework => "fw3",
            #[cfg(feature = "chiwriter")]
            Format::ChiWriter => "chi",
            #[cfg(feature = "pocketword")]
            Format::PocketWord => "psw",
            #[cfg(feature = "ichitaro")]
            Format::Ichitaro => "jtd",
            #[cfg(feature = "dagesh")]
            Format::Dagesh => "dgs",
            #[cfg(feature = "justwrite")]
            Format::JustWrite => "jw",
            #[cfg(feature = "stwriter")]
            Format::StWriter => "stw",
            #[cfg(feature = "deskmate")]
            Format::DeskMate => "doc",
            #[cfg(feature = "clearlook")]
            Format::Clearlook => "ctx",
            #[cfg(feature = "protext")]
            Format::Protext => "ptx",
            #[cfg(feature = "hangul")]
            Format::Hangul => "hwp",
            #[cfg(feature = "textmaker")]
            Format::TextMaker => "tmd",
            #[cfg(feature = "psion")]
            Format::PsionWord => "wrd",
            #[cfg(feature = "quill")]
            Format::Quill => "doc",
            #[cfg(feature = "dosword")]
            Format::DosWord => "wd5",
            #[cfg(feature = "dosword")]
            Format::MacWord1 => "doc",
            #[cfg(feature = "macwrite")]
            Format::MacWrite => "mw",
            #[cfg(feature = "macwrite2")]
            Format::MacWrite2 => "mw2",
            #[cfg(feature = "macwritepro")]
            Format::MacWritePro => "mwp",
            #[cfg(feature = "fullwrite")]
            Format::FullWrite => "fwr",
            #[cfg(feature = "firstword")]
            Format::FirstWord => "doc",
            #[cfg(feature = "signum")]
            Format::Signum => "sdo",
            #[cfg(feature = "abiword")]
            Format::AbiWord => "abw",
            #[cfg(feature = "dca")]
            Format::Dca => "rft",
            #[cfg(feature = "geowrite")]
            Format::GeoWrite => "000",
            #[cfg(feature = "odt")]
            Format::OpenDocument => "odt",
            #[cfg(feature = "odt")]
            Format::OpenOffice1 => "sxw",
            #[cfg(feature = "rtf")]
            Format::Rtf => "rtf",
            #[cfg(feature = "nisus")]
            Format::Nisus => "nis",
            #[cfg(feature = "simpletext")]
            Format::SimpleText => "txt",
            #[cfg(feature = "works")]
            Format::Works | Format::PcWorks | Format::Works5 => "wps",
            #[cfg(feature = "wordperfect")]
            Format::WordPerfect4 => "wp4",
            #[cfg(feature = "wordperfect")]
            Format::MacWordPerfect => "wpm",
            #[cfg(feature = "wordperfect")]
            Format::WordPerfect5 => "wp5",
            #[cfg(feature = "wordperfect")]
            Format::WordPerfect6 => "wpd",
            #[cfg(feature = "wordstar")]
            Format::WordStar => "ws",
            #[cfg(feature = "write")]
            Format::Write => "wri",
            #[cfg(feature = "writenow")]
            Format::WriteNow => "wn",
            #[cfg(feature = "writenow")]
            Format::WriteNow2 => "wn2",
        }
    }

    /// Whether documents can be saved in it. All others can be read only.
    pub fn can_save(self) -> bool {
        match self {
            #[cfg(feature = "doc")]
            Format::Word6 | Format::Word2 | Format::MacWord => false,
            #[cfg(feature = "docx")]
            Format::Word2003 => false,
            #[cfg(feature = "dosword")]
            Format::MacWord1 => false,
            #[cfg(feature = "odt")]
            Format::OpenOffice1 => false,
            #[cfg(feature = "wordperfect")]
            Format::WordPerfect4 => false,
            #[cfg(feature = "wordperfect")]
            Format::MacWordPerfect => false,
            #[cfg(feature = "macwrite2")]
            Format::MacWrite2 => false,
            #[cfg(feature = "works")]
            Format::Works | Format::PcWorks | Format::Works5 => false,
            #[cfg(feature = "clarisworks")]
            Format::ClarisWorks => false,
            #[cfg(feature = "macwritepro")]
            Format::MacWritePro => false,
            #[cfg(feature = "amipro")]
            Format::AmiPro => false,
            #[cfg(feature = "firstword")]
            Format::FirstWord => false,
            #[cfg(feature = "simpletext")]
            Format::SimpleText => false,
            #[cfg(feature = "starwriter")]
            Format::StarWriter => false,
            #[cfg(feature = "text602")]
            Format::Text602 => false,
            #[cfg(feature = "appleworks")]
            Format::AppleWorks => false,
            #[cfg(feature = "abiword")]
            Format::AbiWord => false,
            #[cfg(feature = "pfswrite")]
            Format::PfsWrite => false,
            #[cfg(feature = "dca")]
            Format::Dca => false,
            #[cfg(feature = "wordpro")]
            Format::WordPro => false,
            #[cfg(feature = "prowrite")]
            Format::ProWrite => false,
            #[cfg(feature = "wordworth")]
            Format::Wordworth => false,
            #[cfg(feature = "finalwriter")]
            Format::FinalWriter => false,
            #[cfg(feature = "papyrus")]
            Format::Papyrus => false,
            #[cfg(feature = "appleworksgs")]
            Format::AppleWorksGs => false,
            #[cfg(feature = "applix")]
            Format::ApplixWords => false,
            #[cfg(feature = "wordstar2000")]
            Format::WordStar2000 => false,
            #[cfg(feature = "paige")]
            Format::Paige => false,
            #[cfg(feature = "describe")]
            Format::DeScribe => false,
            #[cfg(feature = "geowrite")]
            Format::GeoWrite => false,
            #[cfg(feature = "psion")]
            Format::PsionWord => false,
            #[cfg(feature = "quill")]
            Format::Quill => false,
            #[cfg(feature = "ibmworks")]
            Format::IbmWorks => false,
            #[cfg(feature = "nisus")]
            Format::Nisus => false,
            #[cfg(feature = "fullwrite")]
            Format::FullWrite => false,
            #[cfg(feature = "atariworks")]
            Format::AtariWorks => false,
            #[cfg(feature = "kindwords")]
            Format::KindWords => false,
            #[cfg(feature = "framework")]
            Format::Framework => false,
            #[cfg(feature = "signum")]
            Format::Signum => false,
            #[cfg(feature = "chiwriter")]
            Format::ChiWriter => false,
            #[cfg(feature = "wordstarwindows")]
            Format::WordStarWindows => false,
            #[cfg(feature = "pocketword")]
            Format::PocketWord => false,
            #[cfg(feature = "hangul")]
            Format::Hangul => false,
            #[cfg(feature = "textmaker")]
            Format::TextMaker => false,
            #[cfg(feature = "tempusword")]
            Format::TempusWord => false,
            #[cfg(feature = "ichitaro")]
            Format::Ichitaro => false,
            #[cfg(feature = "dagesh")]
            Format::Dagesh => false,
            #[cfg(feature = "justwrite")]
            Format::JustWrite => false,
            #[cfg(feature = "stwriter")]
            Format::StWriter => false,
            #[cfg(feature = "deskmate")]
            Format::DeskMate => false,
            #[cfg(feature = "clearlook")]
            Format::Clearlook => false,
            #[cfg(feature = "protext")]
            Format::Protext => false,
            #[allow(unreachable_patterns, reason = "every format may be off")]
            _ => true,
        }
    }

    /// The kinds of pictures that can be saved in it and that programs show there: for the formats of old programs those programs, and for the
    /// others the ones of today. None for a format that can be read only.
    pub fn shown_pictures(self) -> &'static [PictureKind] {
        #[allow(unused_imports, reason = "every format may be off")]
        use PictureKind::*;
        match self {
            #[cfg(feature = "doc")]
            Format::Doc => &[Png, Jpeg, Tiff, Dib, Wmf, Emf],
            #[cfg(feature = "docx")]
            Format::Docx => &[Png, Jpeg, Gif, Tiff, Svg, Dib, Wmf, Emf],
            #[cfg(feature = "macwrite")]
            Format::MacWrite => &[Pict],
            #[cfg(feature = "odt")]
            Format::OpenDocument => &[Png, Jpeg, Gif, Tiff, Svg, Dib, Wmf, Emf],
            #[cfg(feature = "rtf")]
            Format::Rtf => &[Png, Jpeg, Dib, Wmf, Emf],
            #[cfg(feature = "wordperfect")]
            Format::WordPerfect5 | Format::WordPerfect6 => &[Wpg],
            #[cfg(feature = "write")]
            Format::Write => &[Dib, Wmf],
            #[cfg(feature = "writenow")]
            Format::WriteNow | Format::WriteNow2 => &[Pict],
            #[allow(unreachable_patterns, reason = "every format may be off")]
            _ => &[],
        }
    }

    /// Whether a file is in this format, by its bytes.
    pub fn matches(self, data: &[u8]) -> Match {
        // Not used if every format is off.
        let _ = data;
        match self {
            #[cfg(feature = "doc")]
            Format::Word6 if docmeleon_doc::is_old_doc(data) => Match::Sure,
            #[cfg(feature = "doc")]
            Format::Doc if docmeleon_doc::is_doc(data) && !docmeleon_doc::is_old_doc(data) => Match::Sure,
            #[cfg(feature = "doc")]
            Format::Word2 if docmeleon_doc::is_early_windows_doc(data) => Match::Sure,
            #[cfg(feature = "doc")]
            Format::MacWord if docmeleon_doc::is_mac_doc(data) => Match::Sure,
            #[cfg(feature = "doc")]
            Format::Doc | Format::Word6 | Format::Word2 | Format::MacWord => Match::No,
            #[cfg(feature = "docx")]
            Format::Docx if docmeleon_docx::is_docx(data) => Match::Sure,
            #[cfg(feature = "docx")]
            Format::Word2003 if docmeleon_docx::is_word2003(data) => Match::Sure,
            #[cfg(feature = "docx")]
            Format::Docx | Format::Word2003 => Match::No,
            #[cfg(feature = "clarisworks")]
            Format::ClarisWorks if docmeleon_clarisworks::is_clarisworks(data) => Match::Sure,
            #[cfg(feature = "clarisworks")]
            Format::ClarisWorks => Match::No,
            #[cfg(feature = "amipro")]
            Format::AmiPro if docmeleon_amipro::is_amipro(data) => Match::Sure,
            #[cfg(feature = "amipro")]
            Format::AmiPro => Match::No,
            #[cfg(feature = "appleworks")]
            Format::AppleWorks if docmeleon_appleworks::is_appleworks(data) => Match::Sure,
            #[cfg(feature = "appleworks")]
            Format::AppleWorks => Match::No,
            #[cfg(feature = "starwriter")]
            Format::StarWriter if docmeleon_starwriter::is_starwriter(data) => Match::Sure,
            #[cfg(feature = "starwriter")]
            Format::StarWriter => Match::No,
            #[cfg(feature = "text602")]
            Format::Text602 if docmeleon_text602::is_text602(data) => Match::Sure,
            #[cfg(feature = "text602")]
            Format::Text602 => Match::No,
            #[cfg(feature = "pfswrite")]
            Format::PfsWrite if docmeleon_pfswrite::is_pfswrite(data) => Match::Sure,
            #[cfg(feature = "pfswrite")]
            Format::PfsWrite => Match::No,
            #[cfg(feature = "wordpro")]
            Format::WordPro if docmeleon_wordpro::is_word_pro(data) => Match::Sure,
            #[cfg(feature = "wordpro")]
            Format::WordPro => Match::No,
            #[cfg(feature = "prowrite")]
            Format::ProWrite if docmeleon_prowrite::is_prowrite(data) => Match::Sure,
            #[cfg(feature = "prowrite")]
            Format::ProWrite => Match::No,
            #[cfg(feature = "wordworth")]
            Format::Wordworth if docmeleon_wordworth::is_wordworth(data) => Match::Sure,
            #[cfg(feature = "wordworth")]
            Format::Wordworth => Match::No,
            #[cfg(feature = "finalwriter")]
            Format::FinalWriter if docmeleon_finalwriter::is_final_writer(data) => Match::Sure,
            #[cfg(feature = "finalwriter")]
            Format::FinalWriter => Match::No,
            #[cfg(feature = "kindwords")]
            Format::KindWords if docmeleon_kindwords::is_kindwords(data) => Match::Sure,
            #[cfg(feature = "kindwords")]
            Format::KindWords => Match::No,
            #[cfg(feature = "papyrus")]
            Format::Papyrus if docmeleon_papyrus::is_papyrus(data) => Match::Sure,
            #[cfg(feature = "papyrus")]
            Format::Papyrus => Match::No,
            #[cfg(feature = "appleworksgs")]
            Format::AppleWorksGs if docmeleon_appleworksgs::is_apple_works_gs(data) => Match::Sure,
            #[cfg(feature = "appleworksgs")]
            Format::AppleWorksGs => Match::No,
            #[cfg(feature = "applix")]
            Format::ApplixWords if docmeleon_applix::is_applix(data) => Match::Sure,
            #[cfg(feature = "applix")]
            Format::ApplixWords => Match::No,
            #[cfg(feature = "atariworks")]
            Format::AtariWorks if docmeleon_atariworks::is_atari_works(data) => Match::Sure,
            #[cfg(feature = "atariworks")]
            Format::AtariWorks => Match::No,
            #[cfg(feature = "wordstar2000")]
            Format::WordStar2000 if docmeleon_wordstar2000::is_wordstar_2000(data) => Match::Sure,
            #[cfg(feature = "wordstar2000")]
            Format::WordStar2000 => Match::No,
            #[cfg(feature = "wordstarwindows")]
            Format::WordStarWindows if docmeleon_wordstarwindows::is_wordstar_windows(data) => Match::Sure,
            #[cfg(feature = "wordstarwindows")]
            Format::WordStarWindows => Match::No,
            #[cfg(feature = "tempusword")]
            Format::TempusWord if docmeleon_tempusword::is_tempus_word(data) => Match::Sure,
            #[cfg(feature = "tempusword")]
            Format::TempusWord => Match::No,
            #[cfg(feature = "paige")]
            Format::Paige if docmeleon_paige::is_paige(data) => Match::Sure,
            #[cfg(feature = "paige")]
            Format::Paige => Match::No,
            #[cfg(feature = "describe")]
            Format::DeScribe if docmeleon_describe::is_describe(data) => Match::Sure,
            #[cfg(feature = "describe")]
            Format::DeScribe => Match::No,
            #[cfg(feature = "ibmworks")]
            Format::IbmWorks if docmeleon_ibmworks::is_ibm_works(data) => Match::Sure,
            #[cfg(feature = "ibmworks")]
            Format::IbmWorks => Match::No,
            #[cfg(feature = "framework")]
            Format::Framework if docmeleon_framework::is_framework(data) => Match::Sure,
            #[cfg(feature = "framework")]
            Format::Framework => Match::No,
            #[cfg(feature = "chiwriter")]
            Format::ChiWriter if docmeleon_chiwriter::is_chiwriter(data) => Match::Sure,
            #[cfg(feature = "chiwriter")]
            Format::ChiWriter => Match::No,
            #[cfg(feature = "pocketword")]
            Format::PocketWord if docmeleon_pocketword::is_pocket_word(data) => Match::Sure,
            #[cfg(feature = "pocketword")]
            Format::PocketWord => Match::No,
            #[cfg(feature = "ichitaro")]
            Format::Ichitaro if docmeleon_ichitaro::is_ichitaro(data) => Match::Sure,
            #[cfg(feature = "ichitaro")]
            Format::Ichitaro => Match::No,
            #[cfg(feature = "dagesh")]
            Format::Dagesh if docmeleon_dagesh::is_dagesh(data) => Match::Sure,
            #[cfg(feature = "dagesh")]
            Format::Dagesh => Match::No,
            #[cfg(feature = "justwrite")]
            Format::JustWrite if docmeleon_justwrite::is_just_write(data) => Match::Sure,
            #[cfg(feature = "justwrite")]
            Format::JustWrite => Match::No,
            #[cfg(feature = "stwriter")]
            Format::StWriter if docmeleon_stwriter::is_st_writer(data) => Match::Sure,
            #[cfg(feature = "stwriter")]
            Format::StWriter => Match::No,
            #[cfg(feature = "deskmate")]
            Format::DeskMate if docmeleon_deskmate::is_deskmate(data) => Match::Sure,
            #[cfg(feature = "deskmate")]
            Format::DeskMate => Match::No,
            #[cfg(feature = "clearlook")]
            Format::Clearlook if docmeleon_clearlook::is_clearlook(data) => Match::Sure,
            #[cfg(feature = "clearlook")]
            Format::Clearlook => Match::No,
            #[cfg(feature = "protext")]
            Format::Protext if docmeleon_protext::has_header(data) => Match::Sure,
            #[cfg(feature = "protext")]
            Format::Protext if docmeleon_protext::is_protext(data) => Match::Maybe,
            #[cfg(feature = "protext")]
            Format::Protext => Match::No,
            #[cfg(feature = "hangul")]
            Format::Hangul if docmeleon_hangul::is_hangul(data) => Match::Sure,
            #[cfg(feature = "hangul")]
            Format::Hangul => Match::No,
            #[cfg(feature = "textmaker")]
            Format::TextMaker if docmeleon_textmaker::is_textmaker(data) => Match::Sure,
            #[cfg(feature = "textmaker")]
            Format::TextMaker => Match::No,
            #[cfg(feature = "psion")]
            Format::PsionWord if docmeleon_psion::is_psion(data) => Match::Sure,
            #[cfg(feature = "psion")]
            Format::PsionWord => Match::No,
            #[cfg(feature = "quill")]
            Format::Quill if docmeleon_quill::is_quill(data) => Match::Sure,
            #[cfg(feature = "quill")]
            Format::Quill => Match::No,
            #[cfg(feature = "dosword")]
            Format::DosWord if docmeleon_dosword::is_dos_word(data) => Match::Sure,
            #[cfg(feature = "dosword")]
            Format::MacWord1 if docmeleon_dosword::is_mac_word(data) => Match::Sure,
            #[cfg(feature = "dosword")]
            Format::DosWord | Format::MacWord1 => Match::No,
            #[cfg(feature = "macwrite")]
            Format::MacWrite if docmeleon_macwrite::is_macwrite(data) => Match::Maybe,
            #[cfg(feature = "macwrite")]
            Format::MacWrite => Match::No,
            #[cfg(feature = "macwrite2")]
            Format::MacWrite2 if docmeleon_macwrite2::is_macwrite2(data) => Match::Sure,
            #[cfg(feature = "macwrite2")]
            Format::MacWrite2 => Match::No,
            #[cfg(feature = "macwritepro")]
            Format::MacWritePro if docmeleon_macwritepro::is_macwritepro(data) => Match::Sure,
            #[cfg(feature = "macwritepro")]
            Format::MacWritePro => Match::No,
            #[cfg(feature = "fullwrite")]
            Format::FullWrite if docmeleon_fullwrite::is_fullwrite(data) => Match::Sure,
            #[cfg(feature = "fullwrite")]
            Format::FullWrite => Match::No,
            #[cfg(feature = "firstword")]
            Format::FirstWord if docmeleon_firstword::is_first_word(data) => Match::Sure,
            #[cfg(feature = "firstword")]
            Format::FirstWord => Match::No,
            #[cfg(feature = "signum")]
            Format::Signum if docmeleon_signum::is_signum(data) => Match::Sure,
            #[cfg(feature = "signum")]
            Format::Signum => Match::No,
            #[cfg(feature = "abiword")]
            Format::AbiWord if docmeleon_abiword::is_abiword(data) => Match::Sure,
            #[cfg(feature = "abiword")]
            Format::AbiWord => Match::No,
            #[cfg(feature = "dca")]
            Format::Dca if docmeleon_dca::is_dca(data) => Match::Sure,
            #[cfg(feature = "dca")]
            Format::Dca => Match::No,
            #[cfg(feature = "geowrite")]
            Format::GeoWrite if docmeleon_geowrite::is_geowrite(data) => Match::Sure,
            #[cfg(feature = "geowrite")]
            Format::GeoWrite => Match::No,
            #[cfg(feature = "odt")]
            Format::OpenDocument if docmeleon_odt::is_odt(data) => Match::Sure,
            #[cfg(feature = "odt")]
            Format::OpenOffice1 if docmeleon_odt::is_sxw(data) => Match::Sure,
            #[cfg(feature = "odt")]
            Format::OpenDocument | Format::OpenOffice1 => Match::No,
            #[cfg(feature = "rtf")]
            Format::Rtf if docmeleon_rtf::is_rtf(data) => Match::Sure,
            #[cfg(feature = "rtf")]
            Format::Rtf => Match::No,
            #[cfg(feature = "nisus")]
            // Its text may be one of another format, such as RTF.
            Format::Nisus if docmeleon_nisus::is_nisus(data) => Match::Maybe,
            #[cfg(feature = "nisus")]
            Format::Nisus => Match::No,
            #[cfg(all(feature = "simpletext", feature = "nisus"))]
            Format::SimpleText if docmeleon_nisus::is_nisus(data) => Match::No,
            #[cfg(feature = "simpletext")]
            Format::SimpleText => match docmeleon_simpletext::kind(data) {
                Some(docmeleon_simpletext::Kind::ReadOnly) => Match::Sure,
                Some(docmeleon_simpletext::Kind::Text) => Match::Maybe,
                None => Match::No,
            },
            #[cfg(feature = "works")]
            Format::Works if docmeleon_works::is_works(data) => Match::Sure,
            #[cfg(feature = "works")]
            Format::PcWorks if docmeleon_works::pc::is_works(data) => Match::Sure,
            #[cfg(feature = "works")]
            Format::Works5 if docmeleon_works::windows::is_works(data) => Match::Sure,
            #[cfg(feature = "works")]
            Format::Works | Format::PcWorks | Format::Works5 => Match::No,
            #[cfg(feature = "wordperfect")]
            Format::WordPerfect4 if wordperfect::four::is_wordperfect(data) => Match::Maybe,
            #[cfg(feature = "wordperfect")]
            Format::WordPerfect4 => Match::No,
            #[cfg(feature = "wordperfect")]
            Format::MacWordPerfect if wordperfect::mac::is_wordperfect(data) => Match::Sure,
            #[cfg(feature = "wordperfect")]
            Format::MacWordPerfect => Match::No,
            #[cfg(feature = "wordperfect")]
            // One with a password is one as well, and says so when it is opened.
            Format::WordPerfect5 => match wordperfect::File::parse(data) {
                Ok(_) | Err(Error::Protected) => Match::Sure,
                Err(_) => Match::No,
            },
            #[cfg(feature = "wordperfect")]
            Format::WordPerfect6 if wordperfect::six::is_wordperfect(data) => Match::Sure,
            #[cfg(feature = "wordperfect")]
            Format::WordPerfect6 => Match::No,
            #[cfg(feature = "wordstar")]
            // Versions 3 and 4 do not say what they are.
            Format::WordStar => match wordstar::version(data) {
                Some(wordstar::Version::Old) => Match::Maybe,
                Some(_) => Match::Sure,
                None => Match::No,
            },
            #[cfg(feature = "write")]
            Format::Write if docmeleon_write::is_write(data) => Match::Sure,
            #[cfg(feature = "write")]
            Format::Write => Match::No,
            #[cfg(feature = "writenow")]
            Format::WriteNow if writenow::version(data) == Some(writenow::Version::New) => Match::Sure,
            #[cfg(feature = "writenow")]
            Format::WriteNow2 if writenow::version(data) == Some(writenow::Version::Old) => Match::Maybe,
            #[cfg(feature = "writenow")]
            Format::WriteNow | Format::WriteNow2 => Match::No,
        }
    }
}

/// The formats a file may be in, the surest only: more than one if they are equal, and none if it is not known. A wrapper in which files
/// of a Macintosh travelled, such as MacBinary, is taken off first.
pub fn recognise(data: &[u8]) -> (Match, Vec<Format>) {
    let found = recognise_bare(data);
    if found.0 == Match::Sure {
        return found;
    }
    let mut budget = Budget::new(&Limits::default());
    match unwrapped(data, &mut budget, |data| recognise_bare(data).0) {
        Ok(Some(inner)) => surest(found, recognise_bare(&inner.data)).0,
        _ => found,
    }
}

/// What a file may be, with its wrapper or without it, and whether it is without. A Macintosh file that says that it is a text may have
/// text of a format in it, but text of which that is as unsure is only text.
fn surest(outer: (Match, Vec<Format>), inner: (Match, Vec<Format>)) -> ((Match, Vec<Format>), bool) {
    if inner.0 > outer.0 { (inner, true) } else { (outer, false) }
}

/// What is in the wrappers around a file, one in another, if a check finds something in there.
fn unwrapped<'a>(
    data: &'a [u8],
    budget: &mut Budget,
    check: impl Fn(&[u8]) -> Match,
) -> Result<Option<DataFork<'a>>, Error> {
    const DEEPEST: usize = 4;
    let mut outer = DataFork { data: data.into(), is_whole: true };
    for _ in 0..DEEPEST {
        let inner = match &outer.data {
            Cow::Borrowed(data) => mac_file::unwrap(data, budget)?,
            Cow::Owned(data) => mac_file::unwrap(data, budget)?
                .map(|inner| DataFork { data: inner.data.into_owned().into(), is_whole: inner.is_whole }),
        };
        let Some(inner) = inner else { break };
        outer = DataFork { is_whole: outer.is_whole && inner.is_whole, data: inner.data };
        if check(&outer.data) != Match::No {
            return Ok(Some(outer));
        }
    }
    Ok(None)
}

fn recognise_bare(data: &[u8]) -> (Match, Vec<Format>) {
    let all = || Format::ALL.iter().map(|&format| (format.matches(data), format));
    let best = all().map(|(sure, _)| sure).max().unwrap_or(Match::No);
    let formats = all().filter(|&(sure, _)| sure == best && sure != Match::No).map(|(_, format)| format);
    (best, formats.collect())
}

/// A document that was opened.
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub struct Opened {
    /// What it was in.
    pub format: Format,
    /// The document.
    pub document: Document,
    /// What the file has and the document has not.
    pub losses: Losses,
}

/// A document that was saved.
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub struct Saved {
    /// The bytes of the file.
    pub data: Vec<u8>,
    /// What the document has and the file has not.
    pub losses: Losses,
}

/// Opens a file of a format that is found out. Of formats that are equally likely, the first that can read it.
/// A wrapper in which files of a Macintosh travelled, such as MacBinary, is taken off first.
pub fn open(data: &[u8], limits: &Limits) -> Result<Opened, Error> {
    let mut found = recognise_bare(data);
    if found.0 != Match::Sure
        && let Some(inner) = unwrapped(data, &mut Budget::new(limits), |data| recognise_bare(data).0)?
    {
        let is_inner;
        (found, is_inner) = surest(found, recognise_bare(&inner.data));
        if is_inner {
            return open_first(&inner, &found.1, limits);
        }
    }
    open_first(&DataFork { data: data.into(), is_whole: true }, &found.1, limits)
}

/// Opens a file as one of a format. A wrapper is taken off if the file is not of that format with it.
pub fn open_as(data: &[u8], format: Format, limits: &Limits) -> Result<Opened, Error> {
    if format.matches(data) == Match::No
        && let Some(inner) = unwrapped(data, &mut Budget::new(limits), |data| format.matches(data))?
    {
        return open_first(&inner, &[format], limits);
    }
    open_bare(data, format, limits)
}

/// Opens it in the first of these formats that can read it.
fn open_first(file: &DataFork<'_>, formats: &[Format], limits: &Limits) -> Result<Opened, Error> {
    let mut error = Error::NotThisFormat;
    for &format in formats {
        match open_bare(&file.data, format, limits) {
            Ok(mut opened) => {
                if !file.is_whole {
                    opened.losses.add(What::Damage, How::Dropped, Place::Document);
                }
                return Ok(opened);
            }
            Err(e) => error = e,
        }
    }
    Err(error)
}

fn open_bare(data: &[u8], format: Format, limits: &Limits) -> Result<Opened, Error> {
    let _ = (data, limits);
    match format {
        #[cfg(feature = "doc")]
        Format::Doc | Format::Word6 | Format::Word2 | Format::MacWord => {
            let is_other = docmeleon_doc::is_old_doc(data) != (format == Format::Word6)
                || docmeleon_doc::is_early_windows_doc(data) != (format == Format::Word2)
                || docmeleon_doc::is_mac_doc(data) != (format == Format::MacWord);
            if is_other {
                return Err(Error::NotThisFormat);
            }
            let (document, losses) = docmeleon_doc::open(data, limits)?;
            Ok(Opened { format, document, losses })
        }
        #[cfg(feature = "docx")]
        Format::Docx | Format::Word2003 => {
            if docmeleon_docx::is_word2003(data) != (format == Format::Word2003) {
                return Err(Error::NotThisFormat);
            }
            let (document, losses) = docmeleon_docx::open(data, limits)?;
            Ok(Opened { format, document, losses })
        }
        #[cfg(feature = "clarisworks")]
        Format::ClarisWorks => {
            let (document, losses) = docmeleon_clarisworks::open(data, limits)?;
            Ok(Opened { format, document, losses })
        }
        #[cfg(feature = "amipro")]
        Format::AmiPro => {
            let (document, losses) = docmeleon_amipro::open(data, limits)?;
            Ok(Opened { format, document, losses })
        }
        #[cfg(feature = "appleworks")]
        Format::AppleWorks => {
            let (document, losses) = docmeleon_appleworks::open(data, limits)?;
            Ok(Opened { format, document, losses })
        }
        #[cfg(feature = "starwriter")]
        Format::StarWriter => {
            let (document, losses) = docmeleon_starwriter::open(data, limits)?;
            Ok(Opened { format, document, losses })
        }
        #[cfg(feature = "text602")]
        Format::Text602 => {
            let (document, losses) = docmeleon_text602::open(data, limits)?;
            Ok(Opened { format, document, losses })
        }
        #[cfg(feature = "pfswrite")]
        Format::PfsWrite => {
            let (document, losses) = docmeleon_pfswrite::open(data, limits)?;
            Ok(Opened { format, document, losses })
        }
        #[cfg(feature = "wordpro")]
        Format::WordPro => {
            let (document, losses) = docmeleon_wordpro::open(data, limits)?;
            Ok(Opened { format, document, losses })
        }
        #[cfg(feature = "prowrite")]
        Format::ProWrite => {
            let (document, losses) = docmeleon_prowrite::open(data, limits)?;
            Ok(Opened { format, document, losses })
        }
        #[cfg(feature = "wordworth")]
        Format::Wordworth => {
            let (document, losses) = docmeleon_wordworth::open(data, limits)?;
            Ok(Opened { format, document, losses })
        }
        #[cfg(feature = "finalwriter")]
        Format::FinalWriter => {
            let (document, losses) = docmeleon_finalwriter::open(data, limits)?;
            Ok(Opened { format, document, losses })
        }
        #[cfg(feature = "kindwords")]
        Format::KindWords => {
            let (document, losses) = docmeleon_kindwords::open(data, limits)?;
            Ok(Opened { format, document, losses })
        }
        #[cfg(feature = "papyrus")]
        Format::Papyrus => {
            let (document, losses) = docmeleon_papyrus::open(data, limits)?;
            Ok(Opened { format, document, losses })
        }
        #[cfg(feature = "appleworksgs")]
        Format::AppleWorksGs => {
            let (document, losses) = docmeleon_appleworksgs::open(data, limits)?;
            Ok(Opened { format, document, losses })
        }
        #[cfg(feature = "applix")]
        Format::ApplixWords => {
            let (document, losses) = docmeleon_applix::open(data, limits)?;
            Ok(Opened { format, document, losses })
        }
        #[cfg(feature = "atariworks")]
        Format::AtariWorks => {
            let (document, losses) = docmeleon_atariworks::open(data, limits)?;
            Ok(Opened { format, document, losses })
        }
        #[cfg(feature = "wordstar2000")]
        Format::WordStar2000 => {
            let (document, losses) = docmeleon_wordstar2000::open(data, limits)?;
            Ok(Opened { format, document, losses })
        }
        #[cfg(feature = "wordstarwindows")]
        Format::WordStarWindows => {
            let (document, losses) = docmeleon_wordstarwindows::open(data, limits)?;
            Ok(Opened { format, document, losses })
        }
        #[cfg(feature = "tempusword")]
        Format::TempusWord => {
            let (document, losses) = docmeleon_tempusword::open(data, limits)?;
            Ok(Opened { format, document, losses })
        }
        #[cfg(feature = "paige")]
        Format::Paige => {
            let (document, losses) = docmeleon_paige::open(data, limits)?;
            Ok(Opened { format, document, losses })
        }
        #[cfg(feature = "describe")]
        Format::DeScribe => {
            let (document, losses) = docmeleon_describe::open(data, limits)?;
            Ok(Opened { format, document, losses })
        }
        #[cfg(feature = "ibmworks")]
        Format::IbmWorks => {
            let (document, losses) = docmeleon_ibmworks::open(data, limits)?;
            Ok(Opened { format, document, losses })
        }
        #[cfg(feature = "framework")]
        Format::Framework => {
            let (document, losses) = docmeleon_framework::open(data, limits)?;
            Ok(Opened { format, document, losses })
        }
        #[cfg(feature = "chiwriter")]
        Format::ChiWriter => {
            let (document, losses) = docmeleon_chiwriter::open(data, limits)?;
            Ok(Opened { format, document, losses })
        }
        #[cfg(feature = "pocketword")]
        Format::PocketWord => {
            let (document, losses) = docmeleon_pocketword::open(data, limits)?;
            Ok(Opened { format, document, losses })
        }
        #[cfg(feature = "ichitaro")]
        Format::Ichitaro => {
            let (document, losses) = docmeleon_ichitaro::open(data, limits)?;
            Ok(Opened { format, document, losses })
        }
        #[cfg(feature = "dagesh")]
        Format::Dagesh => {
            let (document, losses) = docmeleon_dagesh::open(data, limits)?;
            Ok(Opened { format, document, losses })
        }
        #[cfg(feature = "justwrite")]
        Format::JustWrite => {
            let (document, losses) = docmeleon_justwrite::open(data, limits)?;
            Ok(Opened { format, document, losses })
        }
        #[cfg(feature = "stwriter")]
        Format::StWriter => {
            let (document, losses) = docmeleon_stwriter::open(data, limits)?;
            Ok(Opened { format, document, losses })
        }
        #[cfg(feature = "deskmate")]
        Format::DeskMate => {
            let (document, losses) = docmeleon_deskmate::open(data, limits)?;
            Ok(Opened { format, document, losses })
        }
        #[cfg(feature = "clearlook")]
        Format::Clearlook => {
            let (document, losses) = docmeleon_clearlook::open(data, limits)?;
            Ok(Opened { format, document, losses })
        }
        #[cfg(feature = "protext")]
        Format::Protext => {
            let (document, losses) = docmeleon_protext::open(data, limits)?;
            Ok(Opened { format, document, losses })
        }
        #[cfg(feature = "hangul")]
        Format::Hangul => {
            let (document, losses) = docmeleon_hangul::open(data, limits)?;
            Ok(Opened { format, document, losses })
        }
        #[cfg(feature = "textmaker")]
        Format::TextMaker => {
            let (document, losses) = docmeleon_textmaker::open(data, limits)?;
            Ok(Opened { format, document, losses })
        }
        #[cfg(feature = "psion")]
        Format::PsionWord => {
            let (document, losses) = docmeleon_psion::open(data, limits)?;
            Ok(Opened { format, document, losses })
        }
        #[cfg(feature = "quill")]
        Format::Quill => {
            let (document, losses) = docmeleon_quill::open(data, limits)?;
            Ok(Opened { format, document, losses })
        }
        #[cfg(feature = "dosword")]
        Format::DosWord | Format::MacWord1 => {
            if docmeleon_dosword::is_mac_word(data) != (format == Format::MacWord1) {
                return Err(Error::NotThisFormat);
            }
            let (document, losses) = docmeleon_dosword::open(data, limits)?;
            Ok(Opened { format, document, losses })
        }
        #[cfg(feature = "macwrite")]
        Format::MacWrite => {
            let (document, losses) = docmeleon_macwrite::open(data, limits)?;
            Ok(Opened { format, document, losses })
        }
        #[cfg(feature = "macwrite2")]
        Format::MacWrite2 => {
            let (document, losses) = docmeleon_macwrite2::open(data, limits)?;
            Ok(Opened { format, document, losses })
        }
        #[cfg(feature = "macwritepro")]
        Format::MacWritePro => {
            let (document, losses) = docmeleon_macwritepro::open(data, limits)?;
            Ok(Opened { format, document, losses })
        }
        #[cfg(feature = "fullwrite")]
        Format::FullWrite => {
            let (document, losses) = docmeleon_fullwrite::open(data, limits)?;
            Ok(Opened { format, document, losses })
        }
        #[cfg(feature = "firstword")]
        Format::FirstWord => {
            let (document, losses) = docmeleon_firstword::open(data, limits)?;
            Ok(Opened { format, document, losses })
        }
        #[cfg(feature = "signum")]
        Format::Signum => {
            let (document, losses) = docmeleon_signum::open(data, limits)?;
            Ok(Opened { format, document, losses })
        }
        #[cfg(feature = "abiword")]
        Format::AbiWord => {
            let (document, losses) = docmeleon_abiword::open(data, limits)?;
            Ok(Opened { format, document, losses })
        }
        #[cfg(feature = "dca")]
        Format::Dca => {
            let (document, losses) = docmeleon_dca::open(data, limits)?;
            Ok(Opened { format, document, losses })
        }
        #[cfg(feature = "geowrite")]
        Format::GeoWrite => {
            let (document, losses) = docmeleon_geowrite::open(data, limits)?;
            Ok(Opened { format, document, losses })
        }
        #[cfg(feature = "odt")]
        Format::OpenDocument | Format::OpenOffice1 => {
            if docmeleon_odt::is_sxw(data) != (format == Format::OpenOffice1) {
                return Err(Error::NotThisFormat);
            }
            let (document, losses) = docmeleon_odt::open(data, limits)?;
            Ok(Opened { format, document, losses })
        }
        #[cfg(feature = "rtf")]
        Format::Rtf => {
            let (document, losses) = docmeleon_rtf::open(data, limits)?;
            Ok(Opened { format, document, losses })
        }
        #[cfg(feature = "nisus")]
        Format::Nisus => {
            let (document, losses) = docmeleon_nisus::open(data, limits)?;
            Ok(Opened { format, document, losses })
        }
        #[cfg(feature = "simpletext")]
        Format::SimpleText => {
            let (document, losses) = docmeleon_simpletext::open(data, limits)?;
            Ok(Opened { format, document, losses })
        }
        #[cfg(feature = "works")]
        Format::Works => {
            let (document, losses) = docmeleon_works::open(data, limits)?;
            Ok(Opened { format, document, losses })
        }
        #[cfg(feature = "works")]
        Format::PcWorks => {
            let (document, losses) = docmeleon_works::pc::open(data, limits)?;
            Ok(Opened { format, document, losses })
        }
        #[cfg(feature = "works")]
        Format::Works5 => {
            let (document, losses) = docmeleon_works::windows::open(data, limits)?;
            Ok(Opened { format, document, losses })
        }
        #[cfg(feature = "wordperfect")]
        Format::WordPerfect4 => {
            let (document, losses) = docmeleon_wordperfect::four::open(data, limits)?;
            Ok(Opened { format, document, losses })
        }
        #[cfg(feature = "wordperfect")]
        Format::MacWordPerfect => {
            let (document, losses) = docmeleon_wordperfect::mac::open(data, limits)?;
            Ok(Opened { format, document, losses })
        }
        #[cfg(feature = "wordperfect")]
        Format::WordPerfect5 => {
            let (document, losses) = docmeleon_wordperfect::open(data, limits)?;
            Ok(Opened { format, document, losses })
        }
        #[cfg(feature = "wordperfect")]
        Format::WordPerfect6 => {
            let (document, losses) = docmeleon_wordperfect::six::open(data, limits)?;
            Ok(Opened { format, document, losses })
        }
        #[cfg(feature = "wordstar")]
        Format::WordStar => {
            let (document, losses) = docmeleon_wordstar::open(data, limits)?;
            Ok(Opened { format, document, losses })
        }
        #[cfg(feature = "write")]
        Format::Write => {
            let (document, losses) = docmeleon_write::open(data, limits)?;
            Ok(Opened { format, document, losses })
        }
        #[cfg(feature = "writenow")]
        Format::WriteNow | Format::WriteNow2 => {
            if format.matches(data) == Match::No {
                return Err(Error::NotThisFormat);
            }
            let (document, losses) = docmeleon_writenow::open(data, limits)?;
            Ok(Opened { format, document, losses })
        }
    }
}

/// Saves a document in a format, if [`Format::can_save`] says that it can be.
pub fn save(document: &Document, format: Format, limits: &Limits) -> Result<Saved, Error> {
    let _ = (document, limits);
    match format {
        #[cfg(feature = "doc")]
        Format::Doc => {
            let (data, losses) = docmeleon_doc::save(document, limits)?;
            Ok(Saved { data, losses })
        }
        #[cfg(feature = "doc")]
        Format::Word6 | Format::Word2 | Format::MacWord => Err(Error::UnsupportedVersion),
        #[cfg(feature = "dosword")]
        Format::MacWord1 => Err(Error::UnsupportedVersion),
        #[cfg(feature = "docx")]
        Format::Word2003 => Err(Error::UnsupportedVersion),
        #[cfg(feature = "docx")]
        Format::Docx => {
            let (data, losses) = docmeleon_docx::save(document, limits)?;
            Ok(Saved { data, losses })
        }
        #[cfg(feature = "clarisworks")]
        Format::ClarisWorks => Err(Error::UnsupportedVersion),
        #[cfg(feature = "amipro")]
        Format::AmiPro => Err(Error::UnsupportedVersion),
        #[cfg(feature = "appleworks")]
        Format::AppleWorks => Err(Error::UnsupportedVersion),
        #[cfg(feature = "starwriter")]
        Format::StarWriter => Err(Error::UnsupportedVersion),
        #[cfg(feature = "text602")]
        Format::Text602 => Err(Error::UnsupportedVersion),
        #[cfg(feature = "pfswrite")]
        Format::PfsWrite => Err(Error::UnsupportedVersion),
        #[cfg(feature = "wordpro")]
        Format::WordPro => Err(Error::UnsupportedVersion),
        #[cfg(feature = "prowrite")]
        Format::ProWrite => Err(Error::UnsupportedVersion),
        #[cfg(feature = "wordworth")]
        Format::Wordworth => Err(Error::UnsupportedVersion),
        #[cfg(feature = "finalwriter")]
        Format::FinalWriter => Err(Error::UnsupportedVersion),
        #[cfg(feature = "kindwords")]
        Format::KindWords => Err(Error::UnsupportedVersion),
        #[cfg(feature = "papyrus")]
        Format::Papyrus => Err(Error::UnsupportedVersion),
        #[cfg(feature = "appleworksgs")]
        Format::AppleWorksGs => Err(Error::UnsupportedVersion),
        #[cfg(feature = "applix")]
        Format::ApplixWords => Err(Error::UnsupportedVersion),
        #[cfg(feature = "atariworks")]
        Format::AtariWorks => Err(Error::UnsupportedVersion),
        #[cfg(feature = "wordstar2000")]
        Format::WordStar2000 => Err(Error::UnsupportedVersion),
        #[cfg(feature = "wordstarwindows")]
        Format::WordStarWindows => Err(Error::UnsupportedVersion),
        #[cfg(feature = "tempusword")]
        Format::TempusWord => Err(Error::UnsupportedVersion),
        #[cfg(feature = "paige")]
        Format::Paige => Err(Error::UnsupportedVersion),
        #[cfg(feature = "describe")]
        Format::DeScribe => Err(Error::UnsupportedVersion),
        #[cfg(feature = "ibmworks")]
        Format::IbmWorks => Err(Error::UnsupportedVersion),
        #[cfg(feature = "framework")]
        Format::Framework => Err(Error::UnsupportedVersion),
        #[cfg(feature = "chiwriter")]
        Format::ChiWriter => Err(Error::UnsupportedVersion),
        #[cfg(feature = "pocketword")]
        Format::PocketWord => Err(Error::UnsupportedVersion),
        #[cfg(feature = "ichitaro")]
        Format::Ichitaro => Err(Error::UnsupportedVersion),
        #[cfg(feature = "dagesh")]
        Format::Dagesh => Err(Error::UnsupportedVersion),
        #[cfg(feature = "justwrite")]
        Format::JustWrite => Err(Error::UnsupportedVersion),
        #[cfg(feature = "stwriter")]
        Format::StWriter => Err(Error::UnsupportedVersion),
        #[cfg(feature = "deskmate")]
        Format::DeskMate => Err(Error::UnsupportedVersion),
        #[cfg(feature = "clearlook")]
        Format::Clearlook => Err(Error::UnsupportedVersion),
        #[cfg(feature = "protext")]
        Format::Protext => Err(Error::UnsupportedVersion),
        #[cfg(feature = "hangul")]
        Format::Hangul => Err(Error::UnsupportedVersion),
        #[cfg(feature = "textmaker")]
        Format::TextMaker => Err(Error::UnsupportedVersion),
        #[cfg(feature = "psion")]
        Format::PsionWord => Err(Error::UnsupportedVersion),
        #[cfg(feature = "quill")]
        Format::Quill => Err(Error::UnsupportedVersion),
        #[cfg(feature = "dosword")]
        Format::DosWord => {
            let (data, losses) = docmeleon_dosword::save(document, limits)?;
            Ok(Saved { data, losses })
        }
        #[cfg(feature = "macwrite")]
        Format::MacWrite => {
            let (data, losses) = docmeleon_macwrite::save(document, limits)?;
            Ok(Saved { data, losses })
        }
        #[cfg(feature = "macwrite2")]
        Format::MacWrite2 => Err(Error::UnsupportedVersion),
        #[cfg(feature = "macwritepro")]
        Format::MacWritePro => Err(Error::UnsupportedVersion),
        #[cfg(feature = "fullwrite")]
        Format::FullWrite => Err(Error::UnsupportedVersion),
        #[cfg(feature = "firstword")]
        Format::FirstWord => Err(Error::UnsupportedVersion),
        #[cfg(feature = "signum")]
        Format::Signum => Err(Error::UnsupportedVersion),
        #[cfg(feature = "abiword")]
        Format::AbiWord => Err(Error::UnsupportedVersion),
        #[cfg(feature = "dca")]
        Format::Dca => Err(Error::UnsupportedVersion),
        #[cfg(feature = "geowrite")]
        Format::GeoWrite => Err(Error::UnsupportedVersion),
        #[cfg(feature = "odt")]
        Format::OpenOffice1 => Err(Error::UnsupportedVersion),
        #[cfg(feature = "odt")]
        Format::OpenDocument => {
            let (data, losses) = docmeleon_odt::save(document, limits)?;
            Ok(Saved { data, losses })
        }
        #[cfg(feature = "rtf")]
        Format::Rtf => {
            let (data, losses) = docmeleon_rtf::save(document, limits)?;
            Ok(Saved { data, losses })
        }
        #[cfg(feature = "nisus")]
        Format::Nisus => Err(Error::UnsupportedVersion),
        #[cfg(feature = "simpletext")]
        Format::SimpleText => Err(Error::UnsupportedVersion),
        #[cfg(feature = "works")]
        Format::Works | Format::PcWorks | Format::Works5 => Err(Error::UnsupportedVersion),
        #[cfg(feature = "wordperfect")]
        Format::WordPerfect4 => Err(Error::UnsupportedVersion),
        #[cfg(feature = "wordperfect")]
        Format::MacWordPerfect => Err(Error::UnsupportedVersion),
        #[cfg(feature = "wordperfect")]
        Format::WordPerfect5 => {
            let (data, losses) = docmeleon_wordperfect::save(document, limits)?;
            Ok(Saved { data, losses })
        }
        #[cfg(feature = "wordperfect")]
        Format::WordPerfect6 => {
            let (data, losses) = docmeleon_wordperfect::six::save(document, limits)?;
            Ok(Saved { data, losses })
        }
        #[cfg(feature = "wordstar")]
        Format::WordStar => {
            let (data, losses) = docmeleon_wordstar::save(document, limits)?;
            Ok(Saved { data, losses })
        }
        #[cfg(feature = "write")]
        Format::Write => {
            let (data, losses) = docmeleon_write::save(document, limits)?;
            Ok(Saved { data, losses })
        }
        #[cfg(feature = "writenow")]
        Format::WriteNow | Format::WriteNow2 => {
            let is_old = format == Format::WriteNow2;
            let version = if is_old { writenow::Version::Old } else { writenow::Version::New };
            let (data, losses) = docmeleon_writenow::save(document, version, limits)?;
            Ok(Saved { data, losses })
        }
    }
}

#[cfg(all(test, feature = "macwrite", feature = "rtf"))]
mod tests {
    use super::*;

    #[cfg(feature = "protext")]
    #[test]
    fn protext_with_and_without_its_header() {
        let mut data = [0; 28];
        data[..6].copy_from_slice(b"\0\0PROT");
        data[18] = 28;
        data[20] = 28;
        data[24] = 28;
        assert_eq!(Format::Protext.matches(&data), Match::Sure);
        assert_eq!(Format::Protext.matches(b"A line \r\x8agoes on.\r\n"), Match::Maybe);
    }

    #[test]
    fn files_are_known_by_their_bytes() {
        assert_eq!(recognise(b"{\\rtf1 a}"), (Match::Sure, vec![Format::Rtf]));
        assert_eq!(recognise(b"{\\pard a}"), (Match::No, vec![]));
        assert_eq!(recognise(b""), (Match::No, vec![]));
        assert_eq!(open(b"plain text", &Limits::default()), Err(Error::NotThisFormat));
    }

    #[cfg(feature = "writenow")]
    #[test]
    fn the_two_kinds_of_writenow() {
        let limits = Limits::default();
        for (format, other, sure) in [
            (Format::WriteNow, Format::WriteNow2, Match::Sure),
            (Format::WriteNow2, Format::WriteNow, Match::Maybe),
        ] {
            let data = save(&Document::default(), format, &limits).unwrap().data;
            assert_eq!(recognise(&data), (sure, vec![format]));
            assert_eq!(open_as(&data, other, &limits), Err(Error::NotThisFormat));
        }
    }

    #[cfg(feature = "amipro")]
    #[test]
    fn ami_pro() {
        let limits = Limits::default();
        let data = b"[ver]\r\n\t4\r\n[edoc]\r\nHello.\r\n>\r\n";
        assert_eq!(recognise(data), (Match::Sure, vec![Format::AmiPro]));
        assert_eq!(open(data, &limits).unwrap().document.sections[0].blocks.len(), 1);
    }

    #[cfg(feature = "wordpro")]
    #[test]
    fn word_pro() {
        assert_eq!(recognise(b"WordPro\0\0"), (Match::Sure, vec![Format::WordPro]));
        // Nothing but the start is there.
        assert_eq!(open(b"WordPro\0\0", &Limits::default()), Err(Error::NotThisFormat));
    }

    #[cfg(feature = "works")]
    #[test]
    fn the_first_works_of_dos() {
        let mut data = vec![0; 0x100];
        for (at, byte) in [(0, 0x01), (1, 0xfe), (0x23, 1), (0x27, 1)] {
            data[at] = byte;
        }
        data.extend(b"Hello.\r\n");
        data[0x26] = 8;
        assert_eq!(recognise(&data), (Match::Sure, vec![Format::PcWorks]));
        assert_eq!(open_as(&data, Format::Works, &Limits::default()), Err(Error::NotThisFormat));
        assert_eq!(open_as(&data, Format::Works5, &Limits::default()), Err(Error::NotThisFormat));
    }

    #[cfg(feature = "wordperfect")]
    #[test]
    fn passwords_and_versions_of_wordperfect() {
        let limits = Limits::default();
        let formats = [Format::WordPerfect5, Format::WordPerfect6];
        for (format, other) in [(formats[0], formats[1]), (formats[1], formats[0])] {
            let mut data = save(&Document::default(), format, &limits).unwrap().data;
            assert_eq!(recognise(&data), (Match::Sure, vec![format]));
            assert_eq!(open_as(&data, other, &limits), Err(Error::UnsupportedVersion));
            data[12] = 1;
            assert_eq!(open(&data, &limits), Err(Error::Protected));
            (data[10], data[12]) = (3, 0);
            assert_eq!(recognise(&data), (Match::No, vec![]));
            assert_eq!(open_as(&data, format, &limits), Err(Error::UnsupportedVersion));
        }
    }

    #[cfg(feature = "wordperfect")]
    #[test]
    fn a_text_with_codes_of_wordperfect() {
        let limits = Limits::default();
        let opened = open(b"One \x9dtwo\x9c.\n", &limits).unwrap();
        assert_eq!((opened.format, recognise(b"One \x9dtwo\x9c.\n").0), (Format::WordPerfect4, Match::Maybe));
        // A text of DOS or Windows is none.
        for text in [&b"One two.\r\n"[..], b"\x81ber \x9d\x9c\r\nzwei\r\n", b"\xfcber\nzwei\n"] {
            assert_eq!(recognise(text), (Match::No, vec![]));
        }
    }

    #[cfg(feature = "doc")]
    #[test]
    fn the_kinds_of_doc() {
        let limits = Limits::default();
        let new = save(&Document::default(), Format::Doc, &limits).unwrap().data;
        // The head of an old one, whose text is one paragraph without a word.
        let mut stream = vec![0; 0x801];
        for (at, byte) in
            [(0, 0xdc), (1, 0xa5), (2, 104), (0x19, 8), (0x1c, 1), (0x1d, 8), (0x34, 1), (0x800, 13)]
        {
            stream[at] = byte;
        }
        let old = doc::File::from_streams([("WordDocument", stream)]).unwrap().to_bytes();
        // One for the Macintosh, with one paragraph without a word too.
        let mut mac = vec![0; 0x101];
        for (at, byte) in [(0, 0xfe), (1, 0x37), (3, 0x23), (0x16, 1), (0x27, 1), (0x100, 13)] {
            mac[at] = byte;
        }
        // One of Word 2, with the same.
        let mut early = vec![0; 0x182];
        for (at, byte) in
            [(0, 0xdb), (1, 0xa5), (2, 45), (0x18, 0x80), (0x19, 1), (0x34, 2), (0x180, 13), (0x181, 10)]
        {
            early[at] = byte;
        }
        for (data, format, other) in [
            (new, Format::Doc, Format::Word6),
            (old, Format::Word6, Format::Word2),
            (early, Format::Word2, Format::MacWord),
            (mac, Format::MacWord, Format::Doc),
        ] {
            assert_eq!(recognise(&data), (Match::Sure, vec![format]));
            assert_eq!(open(&data, &limits).unwrap().format, format);
            assert_eq!(open_as(&data, other, &limits), Err(Error::NotThisFormat));
        }
    }

    #[cfg(feature = "dosword")]
    #[test]
    fn word_for_dos_and_its_relative() {
        let limits = Limits::default();
        let dos = save(&Document::default(), Format::DosWord, &limits).unwrap().data;
        // Of the Macintosh: a head, a page with one paragraph without a word, and nothing that is said of it.
        let mut mac = vec![0; 256];
        for (at, byte) in [(0, 0xfe), (1, 0x32), (4, 0xab), (17, 0x81), (128, 13)] {
            mac[at] = byte;
        }
        for at in (19..30).step_by(2) {
            mac[at] = 2;
        }
        for (data, format, other) in
            [(dos, Format::DosWord, Format::MacWord1), (mac, Format::MacWord1, Format::DosWord)]
        {
            assert_eq!(recognise(&data), (Match::Sure, vec![format]));
            assert_eq!(open(&data, &limits).unwrap().format, format);
            assert_eq!(open_as(&data, other, &limits), Err(Error::NotThisFormat));
        }
        assert!(save(&Document::default(), Format::MacWord1, &limits).is_err());
    }

    #[test]
    fn a_file_in_wrappers() {
        let limits = Limits::default();
        let text = b"{\\rtf1 Hello}";
        // AppleSingle around MacBinary.
        let mut inner = vec![0; 256];
        (inner[1], inner[2], inner[86]) = (1, b'a', text.len() as u8);
        inner[102..106].copy_from_slice(b"mBIN");
        inner[128..128 + text.len()].copy_from_slice(text);
        let mut outer = vec![0, 5, 0x16, 0, 0, 2, 0, 0];
        outer.resize(38, 0);
        (outer[25], outer[29], outer[33], outer[36]) = (1, 1, 38, 1);
        outer.extend(&inner);
        for (data, damage) in [(&inner[..], 0), (&outer, 1)] {
            assert_eq!(recognise(data), (Match::Sure, vec![Format::Rtf]));
            let opened = open(data, &limits).unwrap();
            assert!(opened.format == Format::Rtf && opened.losses.is_empty());
            assert_eq!(open_as(data, Format::Rtf, &limits), Ok(opened));
            assert_eq!(open_as(data, Format::MacWrite, &limits), Err(Error::NotThisFormat));
            // What fills up the end of MacBinary may be missing, but not a part of what stands in the outer one.
            let opened = open(&data[..data.len() - 1], &limits).unwrap();
            assert_eq!(opened.losses.count(What::Damage), damage);
        }
        // Something in a wrapper that is no document.
        inner[128] = 0;
        assert_eq!(open(&inner, &limits), Err(Error::NotThisFormat));
        assert_eq!(recognise(&inner), (Match::No, vec![]));
    }

    #[test]
    fn a_text_of_a_macintosh() {
        use docmeleon_testing::mac_binary;
        let limits = Limits::default();
        let format = |data: &[u8]| (recognise(data), open(data, &limits).map(|opened| opened.format));
        let text = b"Only text, of which nothing says what it is.\r";
        let plain = |sure| ((sure, vec![Format::SimpleText]), Ok(Format::SimpleText));
        assert_eq!(format(&mac_binary(b"ttrottxt", text, b"")), plain(Match::Sure));
        assert_eq!(format(&mac_binary(b"TEXTttxt", text, b"")), plain(Match::Maybe));
        assert_eq!(recognise(text), (Match::No, vec![]));
        // Text in which a format is, and one of a format that only may be it.
        let rtf = mac_binary(b"TEXTttxt", b"{\\rtf1 Hello}", b"");
        assert_eq!(format(&rtf), ((Match::Sure, vec![Format::Rtf]), Ok(Format::Rtf)));
        assert_eq!(open_as(&rtf, Format::SimpleText, &limits).unwrap().format, Format::SimpleText);
        let old = b"Some \x9dbold\x9c text of WordPerfect\n";
        assert_eq!(recognise(old), (Match::Maybe, vec![Format::WordPerfect4]));
        assert_eq!(format(&mac_binary(b"TEXTttxt", old, b"")), plain(Match::Maybe));
        assert_eq!(recognise(&mac_binary(b"????????", old, b"")), (Match::Maybe, vec![Format::WordPerfect4]));
    }

    /// The text of a file of Nisus is one that any program can have made. Its wrapper says that this one did.
    #[test]
    fn a_text_of_nisus() {
        use docmeleon_testing::mac_binary;
        let limits = Limits::default();
        let format = |data: &[u8]| (recognise(data), open(data, &limits).map(|opened| opened.format));
        let text = b"Only text, of which nothing says what it is.\r";
        for kind in [b"TEXTNISI", b"STATNISI", b"GLOSNISI"] {
            let data = mac_binary(kind, text, b"");
            assert_eq!(format(&data), ((Match::Maybe, vec![Format::Nisus]), Ok(Format::Nisus)));
        }
        // Its macros are no documents, and the text of another program is not its own.
        assert_eq!(recognise(&mac_binary(b"SMACNISI", text, b"")), (Match::No, vec![]));
        assert_eq!(recognise(&mac_binary(b"TEXTttxt", text, b"")).1, [Format::SimpleText]);
        let rtf = mac_binary(b"TEXTNISI", b"{\\rtf1 Hello}", b"");
        assert_eq!(format(&rtf), ((Match::Sure, vec![Format::Rtf]), Ok(Format::Rtf)));
    }

    #[test]
    fn from_one_format_to_all() {
        let limits = Limits::default();
        let document = open(b"{\\rtf1 Hello, {\\b world}!\\par}", &limits).unwrap().document;
        for &format in Format::ALL {
            if !format.can_save() {
                assert_eq!(save(&document, format, &limits), Err(Error::UnsupportedVersion));
                continue;
            }
            let saved = save(&document, format, &limits).unwrap();
            assert!(saved.losses.is_empty(), "{format:?}: {:?}", saved.losses);
            let opened = open(&saved.data, &limits).unwrap();
            assert_eq!((opened.format, opened.document.sections[0].blocks.len()), (format, 1));
        }
    }
}
