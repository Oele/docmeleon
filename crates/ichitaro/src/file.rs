//! The file, and of which version it is.

use std::borrow::Cow;

use docmeleon_core::{Budget, Error, Limits};
use docmeleon_packing::ole::{Ole, is_ole};

/// What an older file starts with.
const MARK: &[u8] = b"DOC\0\0\0\0\0";
/// Where it says of which version it is.
const VERSION: usize = 0x12;
/// The stream with the text of a newer file.
pub(crate) const TEXT: &str = "DocumentText";
/// A stream that every newer file has and no other program makes.
const OWN: &str = "DocumentViewStyles";

/// The format of the file.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Version {
    /// Of versions 3 and 4, with the ending .jsw.
    Four,
    /// Of version 5: .jaw.
    Five,
    /// Of versions 6 and 7: .jbw.
    Six,
    /// Of version 8 and later: .jtd. An OLE file.
    Eight,
}

/// A file of Ichitaro.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct File<'a> {
    data: Cow<'a, [u8]>,
    version: Version,
}

impl<'a> File<'a> {
    /// Takes the bytes of a file, if it is one of Ichitaro.
    pub fn parse(data: &'a [u8]) -> Result<File<'a>, Error> {
        let version = version(data)?.ok_or(Error::NotThisFormat)?;
        Ok(File { data: Cow::Borrowed(data), version })
    }

    /// Of which version it is.
    pub fn version(&self) -> Version {
        self.version
    }

    /// Its bytes, as they were read.
    pub fn to_bytes(&self) -> Vec<u8> {
        self.data.to_vec()
    }

    /// The same, with bytes of its own.
    pub fn into_owned(self) -> File<'static> {
        File { data: Cow::Owned(self.data.into_owned()), version: self.version }
    }

    pub(crate) fn data(&self) -> &[u8] {
        &self.data
    }
}

fn version(data: &[u8]) -> Result<Option<Version>, Error> {
    if data.starts_with(MARK) {
        return Ok(match (data.get(VERSION), data.get(VERSION + 1)) {
            (Some(1), Some(0)) => Some(Version::Four),
            (Some(2), Some(0)) => Some(Version::Five),
            (Some(3), Some(0)) => Some(Version::Six),
            _ => None,
        });
    }
    if !is_ole(data) {
        return Ok(None);
    }
    let ole = Ole::open(data, &mut Budget::new(&Limits::default()))?;
    Ok(ole.has(OWN).then_some(Version::Eight))
}

/// Whether bytes are a file of Ichitaro, of whatever version.
pub fn is_ichitaro(data: &[u8]) -> bool {
    matches!(version(data), Ok(Some(_)))
}
