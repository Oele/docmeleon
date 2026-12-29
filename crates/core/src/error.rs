//! Why a file cannot be read or written at all.

use std::fmt;

use crate::What;

/// Why a file cannot be read, or a document not be written. Damage is none: a damaged file is read as far as it goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Error {
    /// The file is not of this format.
    NotThisFormat,
    /// It is, but of a version that is not supported.
    UnsupportedVersion,
    /// It is a spreadsheet, a database or a drawing of a program that also makes documents of this format.
    NoText,
    /// It is protected by a password.
    Protected,
    /// It takes more than the caller allows.
    Limit(Limit),
    /// The format has no room for so much of this.
    DoesNotFit(What),
}

/// Which of the caller's limits was reached.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Limit {
    /// Memory.
    Memory,
    /// Work.
    Work,
    /// How deep things are in each other.
    Depth,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::NotThisFormat => f.write_str("not a file of this format"),
            Error::UnsupportedVersion => f.write_str("a version of the format that is not supported"),
            Error::NoText => f.write_str("a spreadsheet, a database or a drawing, not a document with text"),
            Error::Protected => f.write_str("protected by a password"),
            Error::Limit(Limit::Memory) => f.write_str("takes more memory than allowed"),
            Error::Limit(Limit::Work) => f.write_str("takes more work than allowed"),
            Error::Limit(Limit::Depth) => f.write_str("nested deeper than allowed"),
            Error::DoesNotFit(what) => write!(f, "does not fit the format ({what:?})"),
        }
    }
}

impl std::error::Error for Error {}
