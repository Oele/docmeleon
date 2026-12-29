//! A file: XML, or that packed by gzip.

use docmeleon_core::{Budget, Error};
use docmeleon_packing::xml::{self, Event, Xml};
use docmeleon_packing::zip::{gunzip, gunzip_start};

use crate::names::{Names, Of};

/// So much of a file is looked at to see what it is.
const START: usize = 1 << 14;

/// A file of AbiWord.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct File {
    bytes: Vec<u8>,
    is_packed: bool,
    is_template: bool,
    version: Option<String>,
}

/// Whether a file is one of AbiWord's, packed or not: by its first element.
pub fn is_abiword(data: &[u8]) -> bool {
    File::first(data).is_some()
}

impl File {
    /// Takes a file, if it is one of AbiWord's.
    pub fn parse(data: &[u8]) -> Result<File, Error> {
        let mut file = File::first(data).ok_or(Error::NotThisFormat)?;
        file.bytes = data.to_vec();
        Ok(file)
    }

    /// What the first element says, without the bytes.
    fn first(data: &[u8]) -> Option<File> {
        let unpacked = gunzip_start(data, START);
        let start = unpacked.as_deref().unwrap_or(&data[..data.len().min(START)]);
        let is_xml = start.iter().take(8).any(|&b| b == b'<');
        let text = xml::decode(if is_xml { start } else { return None });
        for event in Xml::<Of>::new(&text) {
            match event {
                Event::Text(text) if text.trim().is_empty() => {}
                // The first versions called it by another name.
                Event::Start(root) if matches!(root.known(), "abiword" | "awml") => {
                    return Some(File {
                        bytes: Vec::new(),
                        is_packed: unpacked.is_some(),
                        is_template: root.attr("template") == Some("true"),
                        version: root
                            .attr("version")
                            .filter(|version| !version.is_empty())
                            .map(str::to_owned),
                    });
                }
                _ => return None,
            }
        }
        None
    }

    /// The file's bytes: those that it was made of.
    pub fn to_bytes(&self) -> Vec<u8> {
        self.bytes.clone()
    }

    /// Whether gzip packed it.
    pub fn is_packed(&self) -> bool {
        self.is_packed
    }

    /// Whether it is a template: an example to begin new documents with.
    pub fn is_template(&self) -> bool {
        self.is_template
    }

    /// The version of AbiWord that wrote it, as it says so itself: "2.0.5".
    pub fn version(&self) -> Option<&str> {
        self.version.as_deref()
    }

    /// The XML in it.
    pub(crate) fn text(&self, budget: &mut Budget) -> Result<String, Error> {
        budget.memory(self.bytes.len())?;
        budget.work(self.bytes.len())?;
        let unpacked = gunzip(&self.bytes, budget)?;
        let text = xml::decode(unpacked.as_deref().unwrap_or(&self.bytes)).into_owned();
        budget.memory(text.len())?;
        Ok(text)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_one_and_what_is_not() {
        let head =
            "<?xml version=\"1.0\"?>\n<!DOCTYPE abw PUBLIC \"x\" \"http://www.abisource.com/awml.dtd\">\n";
        for (root, is_one) in [
            ("<abiword version='2.0.5' template='true'>", true),
            ("<!-- a remark --><awml/>", true),
            ("<abiword xmlns='http://www.abisource.com/awml.dtd'", true),
            ("<abiword xmlns='http://example.org/'>", false),
            ("<html><abiword/></html>", false),
            ("text <abiword/>", false),
            ("", false),
        ] {
            let data = format!("{head}{root}").into_bytes();
            assert_eq!(is_abiword(&data), is_one, "{root}");
            assert_eq!(File::parse(&data).is_ok(), is_one);
        }
        let file = File::parse(b"\xef\xbb\xbf<abiword version='2.0.5' template='true'>").unwrap();
        assert_eq!((file.version(), file.is_template(), file.is_packed()), (Some("2.0.5"), true, false));
        for data in [
            &b""[..],
            b"abiword",
            b"\x1f\x8b\x08",
            b"\x1f\x8b\x08\0\0\0\0\0\0\0\xff\xff",
            b"{\\rtf1 <abiword/>}",
        ] {
            assert_eq!(File::parse(data), Err(Error::NotThisFormat));
        }
    }
}
