//! The first layer: a file and its parts.

use docmeleon_core::{Budget, Error, Limits};
use docmeleon_packing::xml::{self, Event, Xml, escape};
use docmeleon_packing::zip::{Writer, Zip, is_zip};

use crate::names::{ADDRESSES, Of};

/// How the names of all kinds of text documents start.
const TEXT: &str = "application/vnd.oasis.opendocument.text";

/// The same for OpenOffice 1, StarOffice 6 and StarOffice 7.
const FIRST_TEXT: &str = "application/vnd.sun.xml.writer";

/// Which format a file is in.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Edition {
    /// OpenDocument.
    OpenDocument,
    /// That of OpenOffice 1, from which it was made. This library reads it, and does not write it.
    OpenOffice1,
}

/// How a file has its parts.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Form {
    /// In a ZIP file, as .odt and .ott have them.
    Package,
    /// All in one XML file, as .fodt has them.
    Flat,
}

/// A part of a file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Part {
    /// Its name in the package: "content.xml".
    pub name: String,
    /// What is in it.
    pub data: Vec<u8>,
}

/// A file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct File {
    form: Form,
    kind: String,
    bytes: Vec<u8>,
}

/// Whether bytes are those of a text document in OpenDocument.
pub fn is_odt(data: &[u8]) -> bool {
    is_of(data, Edition::OpenDocument)
}

/// Whether bytes are those of a text document of OpenOffice 1, StarOffice 6 or StarOffice 7.
pub fn is_sxw(data: &[u8]) -> bool {
    is_of(data, Edition::OpenOffice1)
}

fn is_of(data: &[u8], edition: Edition) -> bool {
    File::parse(data, &Limits::default()).is_ok_and(|file| file.edition() == edition)
}

impl File {
    /// Takes a file, if it is a text document or a template for one.
    pub fn parse(data: &[u8], limits: &Limits) -> Result<File, Error> {
        let mut budget = Budget::new(limits);
        budget.memory(data.len())?;
        let form = if is_zip(data) { Form::Package } else { Form::Flat };
        let kind = match form {
            Form::Package => kind_of_package(data, &mut budget)?,
            Form::Flat => kind_of_flat(data, &mut budget)?,
        };
        let is_text = |kind: &String| kind.starts_with(TEXT) || kind.starts_with(FIRST_TEXT);
        let kind = kind.filter(is_text).ok_or(Error::NotThisFormat)?;
        Ok(File { form, kind, bytes: data.to_vec() })
    }

    /// The file's bytes: those that it was made of.
    pub fn to_bytes(&self) -> Vec<u8> {
        self.bytes.clone()
    }

    /// Which format it is in.
    pub fn edition(&self) -> Edition {
        if self.kind.starts_with(FIRST_TEXT) { Edition::OpenOffice1 } else { Edition::OpenDocument }
    }

    /// How it has its parts.
    pub fn form(&self) -> Form {
        self.form
    }

    /// Whether it is a template: an example to begin new documents with.
    pub fn is_template(&self) -> bool {
        self.kind.ends_with("-template") || self.kind.ends_with(".template")
    }

    /// Its parts, in the file's order. A flat file has one, without a name.
    pub fn parts(&self, limits: &Limits) -> Result<Vec<Part>, Error> {
        let mut budget = Budget::new(limits);
        if self.form == Form::Flat {
            budget.memory(self.bytes.len())?;
            return Ok(vec![Part { name: String::new(), data: self.bytes.clone() }]);
        }
        let zip = Zip::open(&self.bytes, &mut budget)?;
        let mut parts = Vec::new();
        for name in zip.names() {
            if let Some(part) = zip.part(name, &mut budget)? {
                budget.memory(part.data.len() + name.len() + size_of::<Part>())?;
                parts.push(Part { name: name.to_owned(), data: part.data.into_owned() });
            }
        }
        Ok(parts)
    }

    /// A package of these parts. What kind of file it is and the list of its parts are made here, and are left out of `parts`.
    pub fn from_parts(parts: &[Part]) -> Result<File, Error> {
        let mut writer = Writer::default();
        // First and as it is, so that whoever looks at the first bytes sees what it is.
        writer.store("mimetype", TEXT.as_bytes());
        let mut list = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<manifest:manifest");
        for (_, prefix, address) in ADDRESSES.iter().filter(|(of, ..)| *of == Of::Manifest) {
            list.push_str(&format!(" xmlns:{prefix}=\"{address}\""));
        }
        list.push_str(" manifest:version=\"1.3\">");
        list.push_str(&format!(
            "\n<manifest:file-entry manifest:full-path=\"/\" manifest:version=\"1.3\" manifest:media-type=\"{TEXT}\"/>"
        ));
        for part in parts.iter().filter(|part| !is_made_here(&part.name)) {
            writer.add(&part.name, &part.data);
            list.push_str("\n<manifest:file-entry manifest:full-path=\"");
            escape(&part.name, &mut list);
            list.push_str(&format!("\" manifest:media-type=\"{}\"/>", media_type(&part.name)));
        }
        list.push_str("\n</manifest:manifest>\n");
        writer.add("META-INF/manifest.xml", list.as_bytes());
        Ok(File { form: Form::Package, kind: TEXT.to_owned(), bytes: writer.finish()? })
    }

    pub(crate) fn bytes(&self) -> &[u8] {
        &self.bytes
    }
}

fn is_made_here(name: &str) -> bool {
    name == "mimetype" || name == "META-INF/manifest.xml"
}

/// What the ends of names say of parts.
const MEDIA_TYPES: [(&str, &str); 14] = [
    ("xml", "text/xml"),
    ("png", "image/png"),
    ("jpg", "image/jpeg"),
    ("pct", "image/x-pict"),
    ("wmf", "image/x-wmf"),
    ("emf", "image/x-emf"),
    ("bmp", "image/bmp"),
    ("wpg", "image/x-wpg"),
    ("gem", "image/x-gem"),
    ("img", "image/x-gem-img"),
    ("iff", "image/x-ilbm"),
    ("gif", "image/gif"),
    ("tif", "image/tiff"),
    ("svg", "image/svg+xml"),
];

pub(crate) fn media_type(name: &str) -> &'static str {
    let end = name.rsplit('.').next().unwrap_or_default();
    MEDIA_TYPES.iter().find(|(known, _)| *known == end).map_or("", |(_, kind)| *kind)
}

/// What a package says it is. Without a word of its own, its list of parts and then its text say it.
fn kind_of_package(data: &[u8], budget: &mut Budget) -> Result<Option<String>, Error> {
    // A program that does not know what a file is asks this of every ZIP file, so a damaged one is not an error here.
    let zip = match Zip::open(data, budget) {
        Ok(zip) => zip,
        Err(Error::Limit(limit)) => return Err(Error::Limit(limit)),
        Err(_) => return Ok(None),
    };
    if let Some(part) = zip.part("mimetype", budget)?
        && let Ok(kind) = std::str::from_utf8(&part.data)
        && kind.trim().starts_with("application/")
    {
        return Ok(Some(kind.trim().to_owned()));
    }
    if let Some(part) = zip.part("META-INF/manifest.xml", budget)? {
        budget.work(part.data.len())?;
        let text = xml::decode(&part.data);
        for event in Xml::<Of>::new(&text) {
            if let Event::Start(element) = event
                && element.is(Of::Manifest, "file-entry")
                && element.get("full-path") == Some("/")
                && let Some(kind) = element.get("media-type").filter(|kind| !kind.is_empty())
            {
                return Ok(Some(kind.to_owned()));
            }
        }
    }
    if let Some(part) = zip.part("content.xml", budget)? {
        budget.work(part.data.len())?;
        let text = xml::decode(&part.data);
        for event in Xml::<Of>::new(&text) {
            let Event::Start(element) = event else { continue };
            if element.is(Of::Office, "text") {
                return Ok(Some(TEXT.to_owned()));
            }
            if element.is(Of::Office, "document-content") && element.get("class") == Some("text") {
                return Ok(Some(FIRST_TEXT.to_owned()));
            }
        }
    }
    Ok(None)
}

/// What a file that is all XML says it is.
fn kind_of_flat(data: &[u8], budget: &mut Budget) -> Result<Option<String>, Error> {
    // Nothing else starts so, and nothing else has to be looked at as a whole.
    let start = &data[..data.len().min(200)];
    let is_blank = |b: &u8| b.is_ascii_whitespace() || matches!(b, 0 | 0xef | 0xbb | 0xbf | 0xfe | 0xff);
    if start.iter().find(|b| !is_blank(b)) != Some(&b'<') {
        return Ok(None);
    }
    budget.work(data.len())?;
    let text = xml::decode(data);
    budget.memory(text.len())?;
    for event in Xml::<Of>::new(&text) {
        if let Event::Start(element) = event {
            if !element.is(Of::Office, "document") {
                return Ok(None);
            }
            let is_first = element.get("class") == Some("text");
            let kind = element.get("mimetype").or(is_first.then_some(FIRST_TEXT));
            return Ok(kind.map(str::to_owned));
        }
    }
    Ok(None)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn part(name: &str, data: &str) -> Part {
        Part { name: name.to_owned(), data: data.as_bytes().to_vec() }
    }

    #[test]
    fn a_package_and_its_parts() {
        let limits = Limits::default();
        let parts = [part("content.xml", "<a/>"), part("Pictures/1.png", "x")];
        let file = File::from_parts(&parts).unwrap();
        let bytes = file.to_bytes();
        assert_eq!(&bytes[30..38 + TEXT.len()], format!("mimetype{TEXT}").as_bytes());
        assert!(is_odt(&bytes));
        assert_eq!(File::parse(&bytes, &limits), Ok(file.clone()));
        let names: Vec<_> = file.parts(&limits).unwrap().into_iter().map(|part| part.name).collect();
        assert_eq!(names, ["mimetype", "content.xml", "Pictures/1.png", "META-INF/manifest.xml"]);
        assert_eq!(File::from_parts(&file.parts(&limits).unwrap()), Ok(file));
    }

    #[test]
    fn what_is_one_and_what_is_not() {
        let flat = |kind: &str| {
            let office = ADDRESSES[0].2;
            format!("<?xml version='1.0'?>\n<x:document xmlns:x='{office}' x:mimetype='{kind}'/>")
        };
        let file = File::parse(flat(TEXT).as_bytes(), &Limits::default()).unwrap();
        assert_eq!((file.form(), file.is_template()), (Form::Flat, false));
        let file = File::parse(flat(&format!("{TEXT}-template")).as_bytes(), &Limits::default()).unwrap();
        assert!(file.is_template());
        for data in [
            &b""[..],
            b"<",
            b"PK\x03\x04",
            b"{\\rtf1 <office:document>}",
            b"<html/>",
            flat("application/vnd.oasis.opendocument.spreadsheet").as_bytes(),
        ] {
            assert_eq!(File::parse(data, &Limits::default()), Err(Error::NotThisFormat));
        }
        let mut writer = Writer::default();
        writer.add("content.xml", format!("<o:x xmlns:o='{}'><o:text/></o:x>", ADDRESSES[0].2).as_bytes());
        assert!(is_odt(&writer.finish().unwrap()));
        let mut writer = Writer::default();
        writer.add("word/document.xml", b"<office:text/>");
        assert!(!is_odt(&writer.finish().unwrap()));
    }
}
