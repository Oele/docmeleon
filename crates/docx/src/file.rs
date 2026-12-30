//! The package: a ZIP file with parts, most of them XML.

use std::borrow::Cow;

use docmeleon_core::{Budget, Error, Limits};
use docmeleon_packing::zip::{Writer, Zip, is_zip};

use crate::read::flat::form_of;
use crate::read::package::{Package, Store};

/// How a file has its parts.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Form {
    /// In a ZIP file: a .docx.
    Package,
    /// The same parts one after the other in one XML file.
    Flat,
    /// The XML of Word 2003, from which .docx was made. This library reads it, and does not write it.
    Word2003,
}

/// A .docx file, or one of the others.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct File<'a> {
    form: Form,
    data: Cow<'a, [u8]>,
}

impl<'a> File<'a> {
    /// Takes the bytes of a file, if there is a document of Word in it.
    pub fn parse(data: &'a [u8], limits: &Limits) -> Result<File<'a>, Error> {
        let file = File { form: form_of(data).unwrap_or(Form::Package), data: Cow::Borrowed(data) };
        Package::open(&file.data, file.form, &mut Budget::new(limits))?;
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
        Ok(File { form: Form::Package, data: Cow::Owned(zip.finish()?) })
    }

    /// How it has its parts.
    pub fn form(&self) -> Form {
        self.form
    }

    /// The names of its parts, in the order of the file. One of Word 2003 has the parts that a .docx would have.
    pub fn names(&self, limits: &Limits) -> Result<Vec<String>, Error> {
        Ok(Store::open(&self.data, self.form, &mut Budget::new(limits))?.names())
    }

    /// What is in a part, as far as it can be read; none if there is no such part. Capitals in the name make no difference.
    pub fn part(&self, name: &str, limits: &Limits) -> Result<Option<Vec<u8>>, Error> {
        let mut budget = Budget::new(limits);
        let store = Store::open(&self.data, self.form, &mut budget)?;
        Ok(store.part(name, &mut budget)?.map(|(data, _)| data))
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

/// Whether bytes are the XML of Word 2003.
pub fn is_word2003(data: &[u8]) -> bool {
    form_of(data) == Some(Form::Word2003)
}

/// Whether bytes are a file with a document of Word in it, by the names of its parts and their kinds, or such parts in one XML file.
pub fn is_docx(data: &[u8]) -> bool {
    if form_of(data) == Some(Form::Flat) {
        return File::parse(data, &Limits::default()).is_ok();
    }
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
