//! The file: an OLE file with the text in one stream, its tables in another and pictures in a third.

use std::borrow::Cow;

use docmeleon_core::{Budget, Error, Limits};
use docmeleon_packing::ole::{Ole, Writer, is_ole};

use crate::bytes::word;
use crate::fib::{Fib, Kind, MARK, OLD_MARKS, OTHER_MARK};
use crate::old::early::{is_early, kind_of};
use crate::records::Records;

/// The stream with the text.
pub(crate) const MAIN: &str = "WordDocument";
/// The kind of object that a document of Word 97 is.
const CLASS: [u8; 16] = [6, 9, 2, 0, 0, 0, 0, 0, 0xc0, 0, 0, 0, 0, 0, 0, 0x46];

/// A .doc file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct File<'a> {
    data: Cow<'a, [u8]>,
}

impl<'a> File<'a> {
    /// Takes the bytes of a file, if there is a document of Word 6 to 2003 in it, or if it is one of Word 1 or 2 for
    /// Windows or of Word 3 to 5 for the Macintosh.
    pub fn parse(data: &'a [u8], limits: &Limits) -> Result<File<'a>, Error> {
        // Before Word 6 there was no OLE file around the text.
        if word(data, 0) == Some(OTHER_MARK) {
            return Err(Error::UnsupportedVersion);
        }
        if is_early(data) {
            Fib::read(data)?;
            return Ok(File { data: Cow::Borrowed(data) });
        }
        let mut budget = Budget::new(limits);
        let ole = Ole::open(data, &mut budget)?;
        let main = ole.stream(MAIN, &mut budget)?.ok_or(Error::NotThisFormat)?;
        Fib::read_in_ole(&main.data)?;
        Ok(File { data: Cow::Borrowed(data) })
    }

    /// Makes a file of streams, each with its name.
    pub fn from_streams(
        streams: impl IntoIterator<Item = (&'static str, Vec<u8>)>,
    ) -> Result<File<'static>, Error> {
        let mut writer = Writer::new(CLASS);
        streams.into_iter().for_each(|(name, data)| writer.add(name, data));
        Ok(File { data: Cow::Owned(writer.finish()?) })
    }

    /// The names of its streams, those in storages with the names of these before them.
    pub fn names(&self, limits: &Limits) -> Result<Vec<String>, Error> {
        let ole = Ole::open(&self.data, &mut Budget::new(limits))?;
        Ok(ole.names().map(str::to_owned).collect())
    }

    /// What is in a stream, as far as it can be read; none if there is no such stream.
    pub fn stream(&self, name: &str, limits: &Limits) -> Result<Option<Vec<u8>>, Error> {
        let mut budget = Budget::new(limits);
        let ole = Ole::open(&self.data, &mut budget)?;
        Ok(ole.stream(name, &mut budget)?.map(|stream| stream.data.into_owned()))
    }

    /// Its tables, taken apart.
    pub fn records(&self, limits: &Limits) -> Result<Records<'_>, Error> {
        Records::read(&self.data, &mut Budget::new(limits))
    }

    /// Its bytes: of a file that was read those that it had.
    pub fn to_bytes(&self) -> Vec<u8> {
        self.data.to_vec()
    }

    pub(crate) fn into_bytes(self) -> Vec<u8> {
        self.data.into_owned()
    }

    pub(crate) fn data(&self) -> &[u8] {
        &self.data
    }
}

/// The first two bytes of the stream with the text, if bytes are an OLE file with such a stream.
fn mark(data: &[u8]) -> Option<u16> {
    if !is_ole(data) {
        return None;
    }
    let mut budget = Budget::new(&Limits::default());
    let ole = Ole::open(data, &mut budget).ok()?;
    let main = ole.stream(MAIN, &mut budget).ok()??;
    word(&main.data, 0)
}

/// Whether bytes are a file with a document of Word in it: of Word 6 to 2003.
pub fn is_doc(data: &[u8]) -> bool {
    mark(data).is_some_and(|mark| mark == MARK || OLD_MARKS.contains(&mark))
}

/// Whether bytes are a file of Word 3, 4 or 5 for the Macintosh. These have no OLE file around the text.
pub fn is_mac_doc(data: &[u8]) -> bool {
    kind_of(data).is_some_and(Kind::is_of_mac)
}

/// Whether bytes are a file of Word 1 or 2 for Windows. These have none either.
pub fn is_early_windows_doc(data: &[u8]) -> bool {
    kind_of(data).is_some_and(|kind| !kind.is_of_mac())
}

/// Whether bytes are such a file of Word 6 or 95, whose format is another one than that of Word 97 and later.
pub fn is_old_doc(data: &[u8]) -> bool {
    mark(data).is_some_and(|mark| OLD_MARKS.contains(&mark))
}
