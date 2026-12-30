//! Files that are all in one XML: a .docx with its parts one after the other ("Flat OPC"), and the XML of Word 2003, of which the parts
//! that a .docx has are made (see [`first`](super::first)).

use std::collections::HashMap;

use docmeleon_core::{Budget, Error};
use docmeleon_packing::base64;
use docmeleon_packing::xml::{self, Event, Vocabulary};
use docmeleon_packing::zip::plain_name;

use super::first;
use crate::Form;

/// The parts of a file, in its order.
#[derive(Clone, Debug, Default)]
pub(crate) struct Parts {
    parts: Vec<(String, Vec<u8>)>,
    places: HashMap<String, usize>,
    /// Something in the file was not whole.
    pub(crate) is_damaged: bool,
}

impl Parts {
    /// The parts of a file in this form, which is not that of a package.
    pub(crate) fn of(data: &[u8], form: Form, budget: &mut Budget) -> Result<Parts, Error> {
        budget.work(data.len())?;
        let text = xml::decode(data);
        budget.memory(text.len())?;
        if form == Form::Word2003 { first::parts(&text, budget) } else { parts(&text, budget) }
    }

    /// Adds one. Of two with the same name the first counts, as in a package.
    pub(crate) fn add(&mut self, name: &str, data: Vec<u8>, budget: &mut Budget) -> Result<(), Error> {
        budget.memory(data.len() + 2 * name.len() + 200)?;
        self.places.entry(plain_name(name)).or_insert(self.parts.len());
        self.parts.push((name.to_owned(), data));
        Ok(())
    }

    pub(crate) fn names(&self) -> impl Iterator<Item = &str> {
        self.parts.iter().map(|(name, _)| &name[..])
    }

    pub(crate) fn part(&self, name: &str) -> Option<&[u8]> {
        Some(&self.parts[*self.places.get(&plain_name(name))?].1)
    }
}

/// The vocabularies that say what a file is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Of {
    None,
    Package,
    Word2003,
    Other,
}

impl Vocabulary for Of {
    const NONE: Of = Of::None;

    fn of(address: &str) -> Of {
        match address {
            "" => Of::None,
            "http://schemas.microsoft.com/office/2006/xmlPackage" => Of::Package,
            address if first::ADDRESSES.contains(&address) => Of::Word2003,
            _ => Of::Other,
        }
    }

    fn usual(prefix: &str) -> Of {
        match prefix {
            "pkg" => Of::Package,
            "w" => Of::Word2003,
            _ => Of::Other,
        }
    }
}

/// How many bytes are looked at to see what a file is.
const START: usize = 10_000;

/// The form of a file that is all in one XML; none if it is no such file, or no document of Word.
pub(crate) fn form_of(data: &[u8]) -> Option<Form> {
    let start = &data[..data.len().min(START)];
    // Its first sign is this one, whatever comes before it to say how its letters are written.
    let first =
        start.iter().copied().find(|b| !matches!(b, 0 | 0xef | 0xbb | 0xbf | 0xfe | 0xff | b'\t'..=b' '));
    if first != Some(b'<') {
        return None;
    }
    let text = xml::decode(start);
    let root = xml::Xml::<Of>::new(&text).find_map(|event| match event {
        Event::Start(element) => Some((element.of, element.name)),
        _ => None,
    });
    match root? {
        (Of::Package, "package") => Some(Form::Flat),
        (Of::Word2003, "wordDocument") => Some(Form::Word2003),
        _ => None,
    }
}

fn parts(text: &str, budget: &mut Budget) -> Result<Parts, Error> {
    let mut all = Parts::default();
    let xml = &mut xml::Xml::<Of>::new(text);
    let mut name = None;
    while let Some(event) = xml.next() {
        let Event::Start(element) = event else { continue };
        match element.name {
            "part" => name = element.get("name").map(|name| name.trim_start_matches('/').to_owned()),
            "xmlData" => {
                let start = xml.place();
                xml.skip();
                let within = &text[start..xml.place()];
                // Without what ends it, if that is there.
                let end = within.rfind("</").filter(|&end| within[end..].trim_end().ends_with("xmlData>"));
                let within = &within[..end.unwrap_or(within.len())];
                if let Some(name) = name.take() {
                    all.add(&name, within.as_bytes().to_vec(), budget)?;
                }
            }
            "binaryData" => {
                let data = base64::decode(&xml.text());
                if let Some(name) = name.take() {
                    all.add(&name, data, budget)?;
                }
            }
            _ => {}
        }
    }
    all.is_damaged = xml.is_broken();
    Ok(all)
}
