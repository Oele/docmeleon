//! A file, and the streams in it.

use std::borrow::Cow;

use docmeleon_core::{Budget, Error};

use crate::container::Container;
use crate::implode;
use crate::objects::{Id, MAGIC, Objects};

/// What each file begins with.
const START: &[u8] = b"WordPro";
/// Where the main stream begins, whatever the end of the file says.
const MAIN: usize = 16;

/// A file, of which only the start has been looked at.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct File<'a> {
    data: Cow<'a, [u8]>,
}

/// Whether a file is a document of Word Pro. What it calls a SmartMaster, a document to begin others with, is no different.
pub fn is_word_pro(data: &[u8]) -> bool {
    data.starts_with(START)
}

impl<'a> File<'a> {
    /// Takes a file, and looks whether it is one of Word Pro.
    pub fn parse(data: &'a [u8]) -> Result<File<'a>, Error> {
        if is_word_pro(data) { Ok(File { data: Cow::Borrowed(data) }) } else { Err(Error::NotThisFormat) }
    }

    /// The bytes of the file.
    pub fn to_bytes(&self) -> Vec<u8> {
        self.data.to_vec()
    }

    /// The file with bytes of its own.
    pub fn into_owned(self) -> File<'static> {
        File { data: Cow::Owned(self.data.into_owned()) }
    }

    /// Finds the streams and the objects of the main one.
    pub(crate) fn parts(&self, budget: &mut Budget) -> Result<Parts<'_>, Error> {
        let container = Container::open(&self.data, budget)?;
        let main = container.stream(b"WordProData", budget)?;
        // Without it the end of the file is missing.
        let has_main = main.is_some();
        let mut is_whole = has_main;
        let main = main.unwrap_or_else(|| Cow::Borrowed(self.data.get(MAIN..).unwrap_or_default()));
        let main = if main.starts_with(MAGIC) {
            main
        } else {
            let (main, is_all) = implode::explode(&main, budget)?;
            is_whole &= is_all;
            Cow::Owned(main)
        };
        if !main.starts_with(MAGIC) {
            // The document is there, but it is written in a way that is not known.
            return Err(if has_main { Error::UnsupportedVersion } else { Error::NotThisFormat });
        }
        let objects = Objects::read(main, budget)?;
        is_whole &= objects.is_whole;
        Ok(Parts { container, objects, is_whole })
    }
}

/// What is in a file.
pub(crate) struct Parts<'a> {
    container: Container<'a>,
    pub(crate) objects: Objects<'a>,
    /// Nothing of it is missing.
    pub(crate) is_whole: bool,
}

impl<'a> Parts<'a> {
    /// The picture of a graphic, as the program took it in.
    pub(crate) fn picture(&self, id: Id, budget: &mut Budget) -> Result<Option<Cow<'a, [u8]>>, Error> {
        self.container.stream(format!("Gr{:X},{:X}-D", id.1, id.0).as_bytes(), budget)
    }

    /// How the picture of a graphic looked on the screen. Of one that is only linked nothing else is there.
    pub(crate) fn snapshot(&self, id: Id, budget: &mut Budget) -> Result<Option<Cow<'a, [u8]>>, Error> {
        self.container.stream(format!("Gr{:X},{:X}-S", id.1, id.0).as_bytes(), budget)
    }
}
