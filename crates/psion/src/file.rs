//! The file, and which program wrote it.

use std::borrow::Cow;

use docmeleon_core::Error;

/// What a file of the Series 3 begins with.
const THREE: &[u8] = b"PSIONWPDATAFILE\0";
/// What one of the Series 5 does: three numbers for what it is, and a sum of them.
const FIVE: [u8; 16] = [0x37, 0, 0, 0x10, 0x6d, 0, 0, 0x10, 0x7f, 0, 0, 0x10, 0xfe, 0x9f, 0x08, 0x55];

/// Which of the two formats a file has.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Edition {
    /// Word of the Series 3, 3a, 3c, 3mx, the Siena and the Workabout.
    Series3,
    /// Word of the Series 5, 5mx, 7, the Revo and the netBook.
    Series5,
}

/// A file of which only the start has been looked at.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct File<'a> {
    data: Cow<'a, [u8]>,
    edition: Edition,
}

fn edition(data: &[u8]) -> Option<Edition> {
    if data.starts_with(THREE) {
        Some(Edition::Series3)
    } else if data.starts_with(&FIVE) {
        Some(Edition::Series5)
    } else {
        None
    }
}

/// Whether a file is a document of Psion's Word.
pub fn is_psion(data: &[u8]) -> bool {
    edition(data).is_some()
}

impl<'a> File<'a> {
    /// Takes a file, and looks whether it is one of Psion's Word.
    pub fn parse(data: &'a [u8]) -> Result<File<'a>, Error> {
        let edition = edition(data).ok_or(Error::NotThisFormat)?;
        Ok(File { data: Cow::Borrowed(data), edition })
    }

    /// The bytes of the file.
    pub fn to_bytes(&self) -> Vec<u8> {
        self.data.to_vec()
    }

    /// The file with bytes of its own.
    pub fn into_owned(self) -> File<'static> {
        File { data: Cow::Owned(self.data.into_owned()), edition: self.edition }
    }

    /// Which of the two formats it has.
    pub fn edition(&self) -> Edition {
        self.edition
    }

    pub(crate) fn data(&self) -> &[u8] {
        &self.data
    }
}
