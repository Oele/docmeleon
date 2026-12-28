//! The file: an OLE file with the text in one stream, its tables in another and pictures in a third.

use std::borrow::Cow;

use docmeleon_core::{Budget, Error, Limits};
use docmeleon_packing::ole::{Ole, Writer, is_ole};

use crate::bytes::word;
use crate::fib::{Fib, MARK};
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
    /// Takes the bytes of a file, if there is a document of Word 97 to 2003 in it.
    pub fn parse(data: &'a [u8], limits: &Limits) -> Result<File<'a>, Error> {
        // Word 1 and 2 had no OLE file around the text.
        if matches!(word(data, 0), Some(0xa5db | 0xa59b | 0xa59c)) {
            return Err(Error::UnsupportedVersion);
        }
        let mut budget = Budget::new(limits);
        let ole = Ole::open(data, &mut budget)?;
        let main = ole.stream(MAIN, &mut budget)?.ok_or(Error::NotThisFormat)?;
        Fib::read(&main.data)?;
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

/// Whether bytes are a file with a document of Word in it: of Word 97 to 2003, or of 6 and 95, which [`File::parse`] knows but does
/// not read.
pub fn is_doc(data: &[u8]) -> bool {
    is_ole(data) && {
        let mut budget = Budget::new(&Limits::default());
        let Ok(ole) = Ole::open(data, &mut budget) else { return false };
        let main = ole.stream(MAIN, &mut budget).ok().flatten();
        main.is_some_and(|main| matches!(word(&main.data, 0), Some(MARK | 0xa5dc)))
    }
}
