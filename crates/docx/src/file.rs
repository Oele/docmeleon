//! The package: a ZIP file with parts, most of them XML.

use std::borrow::Cow;

use docmeleon_core::{Budget, Error, Limits};
use docmeleon_packing::zip::{Writer, Zip, is_zip};

use crate::read::package::Package;

/// A .docx file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct File<'a> {
    data: Cow<'a, [u8]>,
}

impl<'a> File<'a> {
    /// Takes the bytes of a file, if there is a document of Word in it.
    pub fn parse(data: &'a [u8], limits: &Limits) -> Result<File<'a>, Error> {
        let file = File { data: Cow::Borrowed(data) };
        Package::open(&file.data, &mut Budget::new(limits))?;
        Ok(file)
    }

    /// Makes a file of parts, each with its name.
    pub fn from_parts<'p>(
        parts: impl IntoIterator<Item = (&'p str, &'p [u8])>,
    ) -> Result<File<'static>, Error> {
        let mut zip = Writer::default();
        for (name, data) in parts {
            // Pictures are packed already.
            let is_packed = [".png", ".jpeg", ".gif"].iter().any(|end| name.ends_with(end));
            if is_packed { zip.store(name, data) } else { zip.add(name, data) }
        }
        Ok(File { data: Cow::Owned(zip.finish()?) })
    }

    /// The names of its parts, in the order of the file.
    pub fn names(&self, limits: &Limits) -> Result<Vec<String>, Error> {
        let zip = Zip::open(&self.data, &mut Budget::new(limits))?;
        Ok(zip.names().map(str::to_owned).collect())
    }

    /// What is in a part, as far as it can be read; none if there is no such part. Capitals in the name make no difference.
    pub fn part(&self, name: &str, limits: &Limits) -> Result<Option<Vec<u8>>, Error> {
        let mut budget = Budget::new(limits);
        let zip = Zip::open(&self.data, &mut budget)?;
        Ok(zip.part(name, &mut budget)?.map(|part| part.data.into_owned()))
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

/// Whether bytes are a file with a document of Word in it, by the names of its parts and their kinds.
pub fn is_docx(data: &[u8]) -> bool {
    is_zip(data) && {
        let mut budget = Budget::new(&Limits::default());
        let Ok(zip) = Zip::open(data, &mut budget) else { return false };
        // They have these names in the files of every program, though they need not.
        zip.has("word/document.xml")
            || zip.part("[Content_Types].xml", &mut budget).ok().flatten().is_some_and(|types| {
                let kind = b"wordprocessingml.document.main+xml";
                types.data.windows(kind.len()).any(|bytes| bytes == kind)
            })
    }
}
