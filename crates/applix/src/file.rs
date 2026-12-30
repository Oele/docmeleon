//! A file.

use std::borrow::Cow;

use docmeleon_core::Error;

/// How each file begins. The version comes behind it.
const START: &[u8] = b"*BEGIN WORDS VERSION=";

/// A file, of which only the first line has been looked at.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct File<'a> {
    data: Cow<'a, [u8]>,
}

/// Whether a file is one of Applix Words.
pub fn is_applix(data: &[u8]) -> bool {
    data.starts_with(START)
}

impl<'a> File<'a> {
    /// Takes a file, and looks whether it is one of Applix Words.
    pub fn parse(data: &'a [u8]) -> Result<File<'a>, Error> {
        if is_applix(data) { Ok(File { data: Cow::Borrowed(data) }) } else { Err(Error::NotThisFormat) }
    }

    /// The bytes of the file.
    pub fn to_bytes(&self) -> Vec<u8> {
        self.data.to_vec()
    }

    /// The file with bytes of its own.
    pub fn into_owned(self) -> File<'static> {
        File { data: Cow::Owned(self.data.into_owned()) }
    }

    /// The version of the format: 430 for release 4.3.
    pub fn version(&self) -> Option<u16> {
        let digits = self.data[START.len()..].iter().take_while(|byte| byte.is_ascii_digit()).take(5);
        digits.fold(None, |number: Option<u16>, &digit| {
            number.unwrap_or(0).checked_mul(10)?.checked_add((digit - b'0').into())
        })
    }

    pub(crate) fn data(&self) -> &[u8] {
        &self.data
    }
}
