//! A file: its text and its resources.

use std::borrow::Cow;

use docmeleon_core::{Budget, Error, Limits};
use docmeleon_packing::mac_file;
use docmeleon_packing::mac_resources::resources;

use crate::parts::Parts;

/// The program, and its kinds of files: documents, stationery and glossaries. Its macros are no documents.
const PROGRAM: &[u8; 4] = b"NISI";
const KINDS: [&[u8; 4]; 3] = [b"TEXT", b"STAT", b"GLOS"];

/// Whether this is a file of Nisus in the wrapper of a Macintosh file.
pub fn is_nisus(data: &[u8]) -> bool {
    mac_file::types(data).is_some_and(|[kind, program]| program == *PROGRAM && KINDS.contains(&&kind))
}

/// A file in its wrapper, of which only the kind is looked at; [`File::parts`] goes on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct File<'a> {
    data: Cow<'a, [u8]>,
}

impl<'a> File<'a> {
    /// Takes a file, if it is one of Nisus.
    pub fn parse(data: &'a [u8]) -> Result<File<'a>, Error> {
        if is_nisus(data) { Ok(File { data: Cow::Borrowed(data) }) } else { Err(Error::NotThisFormat) }
    }

    /// The bytes of the file.
    pub fn to_bytes(&self) -> Vec<u8> {
        self.data.to_vec()
    }

    /// What is in the file.
    pub fn parts(&self, limits: &Limits) -> Result<Parts, Error> {
        self.parts_within(&mut Budget::new(limits))
    }

    pub(crate) fn parts_within(&self, budget: &mut Budget) -> Result<Parts, Error> {
        let file = mac_file::file(&self.data, budget)?.ok_or(Error::NotThisFormat)?;
        let is_whole = file.data.is_whole && file.resources.is_whole;
        let all = resources(&file.resources.data, budget)?;
        Parts::new(file.data.data.into_owned(), &all, !is_whole, budget)
    }
}
