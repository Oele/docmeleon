//! The file. Hangul has had two formats with the same ending: up to version 3 one stretch of bytes, and from 5 on an OLE file with
//! streams of records.

use std::borrow::Cow;

use docmeleon_core::{Budget, Error, Limits};
use docmeleon_packing::ole::{Ole, is_ole};

use crate::bytes::{long, word};

/// What every file starts with, or the stream that says what an OLE file is.
const MARK: &[u8] = b"HWP Document File";
/// The stream of an OLE file that says what it is.
pub(crate) const HEAD: &str = "FileHeader";
/// How long the mark is in a file of up to version 3.
pub(crate) const MARK_ROOM: usize = 30;
/// How long what follows it is, with the paper and the margins.
pub(crate) const PAPER_ROOM: usize = 128;
/// How long the title and the like are.
pub(crate) const INFO_ROOM: usize = 1008;
/// Where it says that there is a password.
const PASSWORD: usize = MARK_ROOM + 96;
/// The streams are packed.
pub(crate) const PACKED: u32 = 1;
/// The text cannot be read: there is a password; it is a document for distribution, whose text is enciphered so that only a
/// program of Hancom shows it; it has management of rights, is enciphered with a certificate, or has rights by a certificate.
const LOCKED: u32 = 1 << 1 | 1 << 2 | 1 << 4 | 1 << 8 | 1 << 10;

/// The version of the format, the main part first: 5.0.3.4. Up to version 3 there are two parts only.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Version(pub [u8; 4]);

/// A file with the ending .hwp.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct File<'a> {
    data: Cow<'a, [u8]>,
    version: Version,
}

impl<'a> File<'a> {
    /// Takes the bytes of a file, if it is one of version 2.1, 3 or 5 whose text can be read.
    pub fn parse(data: &'a [u8], limits: &Limits) -> Result<File<'a>, Error> {
        let version = if data.starts_with(MARK) {
            let version = early(data).ok_or(Error::NotThisFormat)?;
            if data.len() < MARK_ROOM + PAPER_ROOM + INFO_ROOM {
                return Err(Error::NotThisFormat);
            }
            if version < Version([2, 1, 0, 0]) {
                return Err(Error::UnsupportedVersion);
            }
            if word(data, PASSWORD) != 0 {
                return Err(Error::Protected);
            }
            version
        } else {
            let head = head(data, &mut Budget::new(limits))?.ok_or(Error::NotThisFormat)?;
            let version = Version(long(&head, 32).to_be_bytes());
            if version.0[0] != 5 {
                return Err(Error::UnsupportedVersion);
            }
            if long(&head, 36) & LOCKED != 0 {
                return Err(Error::Protected);
            }
            version
        };
        Ok(File { data: Cow::Borrowed(data), version })
    }

    /// Of which version of the format it is.
    pub fn version(&self) -> Version {
        self.version
    }

    /// The names of the streams of a file of version 5, those in storages with the names of these before them; none of an earlier
    /// one.
    pub fn names(&self, limits: &Limits) -> Result<Vec<String>, Error> {
        if !self.is_ole() {
            return Ok(Vec::new());
        }
        let ole = Ole::open(&self.data, &mut Budget::new(limits))?;
        Ok(ole.names().map(str::to_owned).collect())
    }

    /// Its bytes, as they were read.
    pub fn to_bytes(&self) -> Vec<u8> {
        self.data.to_vec()
    }

    /// The same, with bytes of its own.
    pub fn into_owned(self) -> File<'static> {
        File { data: Cow::Owned(self.data.into_owned()), version: self.version }
    }

    /// Whether it is an OLE file.
    pub(crate) fn is_ole(&self) -> bool {
        self.version.0[0] >= 5
    }

    pub(crate) fn data(&self) -> &[u8] {
        &self.data
    }
}

/// The version of a file of up to version 3, which is there in letters: "V3.00".
fn early(data: &[u8]) -> Option<Version> {
    let text = data.strip_prefix(MARK)?.strip_prefix(b" V")?;
    match text.get(..4)? {
        [main @ b'1'..=b'3', b'.', part @ b'0'..=b'9', b'0'..=b'9'] => {
            Some(Version([main - b'0', part - b'0', 0, 0]))
        }
        _ => None,
    }
}

/// The stream that says what an OLE file is, if it is one of Hangul.
fn head(data: &[u8], budget: &mut Budget) -> Result<Option<Vec<u8>>, Error> {
    if !is_ole(data) {
        return Ok(None);
    }
    let ole = Ole::open(data, budget)?;
    let head = ole.stream(HEAD, budget)?.map(|stream| stream.data.into_owned());
    Ok(head.filter(|head| head.starts_with(MARK)))
}

/// Whether bytes are a file of Hangul, of whatever version.
pub fn is_hangul(data: &[u8]) -> bool {
    early(data).is_some() || matches!(head(data, &mut Budget::new(&Limits::default())), Ok(Some(_)))
}
