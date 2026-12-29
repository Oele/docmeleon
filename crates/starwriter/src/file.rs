//! The parts of a file.
//!
//! StarWriter 3 to 5 have an OLE file with a stream for the text and others for styles, pages, numberings and pictures. The versions
//! before those have one row of records, of which the same parts are made here.

use std::borrow::Cow;
use std::collections::HashMap;

use docmeleon_core::{Budget, Error, Limits};
use docmeleon_packing::ole::{Ole, is_ole};

use crate::bytes::word_at;
use crate::early;

/// The stream with the text, and where a few early files have it.
const TEXT: [&str; 2] = ["StarWriterDocument", "StarWriterDocument/DocumentContents"];
/// What the files of StarWriter 5 and 6 for DOS begin with.
const DOS: &[u8] = br".\\\ WRITER ";
/// Streams that StarOffice's other programs have.
const OTHERS: [&str; 5] =
    ["StarCalcDocument", "StarDrawDocument", "StarDrawDocument3", "StarMathDocument", "StarChartDocument"];
/// How long the head of the stream with the text is.
const HEAD: usize = 54;

/// A file, of which only the start has been looked at.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct File<'a> {
    data: Cow<'a, [u8]>,
    pub(crate) version: Version,
}

/// The versions whose files are made in different ways.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Version {
    /// From before StarOffice.
    Early,
    Three,
    Four,
    Five,
}

/// Whether a file is of StarWriter, or of another program of StarOffice 3 to 5.
pub fn is_starwriter(data: &[u8]) -> bool {
    !matches!(version(data), Err(Error::NotThisFormat))
}

/// Which version a file is of. An error says that it is a table, a drawing or a formula of StarOffice, or something else.
fn version(data: &[u8]) -> Result<Version, Error> {
    // StarWriter for DOS has files of text, which are not read.
    if data.starts_with(DOS) {
        return Err(Error::UnsupportedVersion);
    }
    if data.starts_with(early::MARK) {
        return if early::is_known(data) { Ok(Version::Early) } else { Err(Error::UnsupportedVersion) };
    }
    if !is_ole(data) {
        return Err(Error::NotThisFormat);
    }
    let mut budget = Budget::new(&Limits::default());
    let ole = Ole::open(data, &mut budget).map_err(|_| Error::NotThisFormat)?;
    for name in TEXT {
        let Some(stream) = ole.stream(name, &mut budget).ok().flatten() else { continue };
        let version = match stream.data.get(..7) {
            Some(b"SW3HDR\0") => Version::Three,
            Some(b"SW4HDR\0") => Version::Four,
            Some(b"SW5HDR\0") => Version::Five,
            _ => continue,
        };
        return Ok(version);
    }
    if OTHERS.iter().any(|name| ole.has(name)) { Err(Error::NoText) } else { Err(Error::NotThisFormat) }
}

impl<'a> File<'a> {
    /// Takes a file, and looks whether it is one of StarWriter.
    pub fn parse(data: &'a [u8]) -> Result<File<'a>, Error> {
        Ok(File { version: version(data)?, data: Cow::Borrowed(data) })
    }

    /// The bytes of the file.
    pub fn to_bytes(&self) -> Vec<u8> {
        self.data.to_vec()
    }

    /// The file with bytes of its own.
    pub fn into_owned(self) -> File<'static> {
        File { data: Cow::Owned(self.data.into_owned()), version: self.version }
    }

    pub(crate) fn data(&self) -> &[u8] {
        &self.data
    }

    /// Takes the streams out of an OLE file, or makes them of an early file.
    pub(crate) fn parts(&self, budget: &mut Budget) -> Result<Parts<'_>, Error> {
        if self.version == Version::Early {
            return early::parts(&self.data, budget);
        }
        /// It has a password.
        const PROTECTED: u16 = 8;
        const FLAGS: usize = 10;
        const SET: usize = 0x2c;
        let ole = Ole::open(&self.data, budget)?;
        let mut is_whole = ole.is_whole();
        let mut take = |name: &str, from: usize| -> Result<Option<Vec<u8>>, Error> {
            let Some(stream) = ole.stream(name, budget)? else { return Ok(None) };
            is_whole &= stream.is_whole;
            let mut data = stream.data.into_owned();
            data.drain(..from.min(data.len()));
            Ok(Some(data))
        };
        let mut text = None;
        for name in TEXT {
            text = text.or(take(name, 0)?.filter(|data| data.starts_with(b"SW")));
        }
        let mut text = text.ok_or(Error::NotThisFormat)?;
        if word_at(&text, FLAGS).is_some_and(|flags| flags & PROTECTED != 0) {
            return Err(Error::Protected);
        }
        let set = text.get(SET).copied().unwrap_or(0);
        text.drain(..HEAD.min(text.len()));
        let styles = take("SfxStyleSheets", 0)?.unwrap_or_default();
        let pages = take("SwPageStyleSheets", HEAD)?.unwrap_or_default();
        let numberings = take("SwNumRules", HEAD)?.unwrap_or_default();
        let info = take("SfxDocumentInfo", 0)?.unwrap_or_default();
        let version = self.version;
        let ole = Some(ole);
        Ok(Parts { version, ole, set, text, styles, pages, numberings, info, is_whole, ..Parts::default() })
    }
}

/// What is in a file.
pub(crate) struct Parts<'a> {
    /// In which form it is.
    pub(crate) version: Version,
    pub(crate) ole: Option<Ole<'a>>,
    /// The pictures of a file that is no OLE file, by the names that their streams would have.
    pub(crate) pictures: HashMap<String, &'a [u8]>,
    /// The number of the set of characters of its text.
    pub(crate) set: u8,
    pub(crate) text: Vec<u8>,
    pub(crate) styles: Vec<u8>,
    pub(crate) pages: Vec<u8>,
    pub(crate) numberings: Vec<u8>,
    pub(crate) info: Vec<u8>,
    /// Nothing of these is missing.
    pub(crate) is_whole: bool,
}

impl Default for Parts<'_> {
    fn default() -> Self {
        Parts {
            version: Version::Five,
            ole: None,
            pictures: HashMap::new(),
            set: 1,
            text: Vec::new(),
            styles: Vec::new(),
            pages: Vec::new(),
            numberings: Vec::new(),
            info: Vec::new(),
            is_whole: true,
        }
    }
}

impl Parts<'_> {
    /// Where the pictures are.
    pub(crate) const PICTURES: &str = "EmbeddedPictures/";
}
