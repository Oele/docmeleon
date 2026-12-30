//! The parts that a .docx consists of, and what belongs to what (ECMA-376 part 2, and part 1, 11).

use std::collections::HashMap;
use std::sync::Arc;

use docmeleon_core::{Budget, Error};
use docmeleon_packing::xml::decode;
use docmeleon_packing::zip::{Zip, plain_name};
use docmeleon_text::{Font, FontFamily};

use super::flat::Parts;
use crate::Form;
use crate::names::{Event, Of, Xml};

/// The headers and footers that are read.
const MOST_BANDS: usize = 5000;

/// What a part says of another: `id` stands for it.
#[derive(Debug)]
struct Relation {
    /// The last word of its type: `styles`, `header`, `image`.
    kind: String,
    /// The name of a part, or an address outside the file.
    target: String,
    is_outside: bool,
}

/// A part of XML, and what it names.
#[derive(Debug, Default)]
pub(crate) struct Text {
    pub(crate) text: String,
    relations: HashMap<String, Relation>,
    /// Their names in the order of the file.
    order: Vec<String>,
}

impl Text {
    /// The name of the part that a name stands for.
    pub(crate) fn inside(&self, id: &str) -> Option<&str> {
        self.relations.get(id).filter(|relation| !relation.is_outside).map(|relation| &relation.target[..])
    }

    /// The address outside the file that a name stands for.
    pub(crate) fn outside(&self, id: &str) -> Option<&str> {
        self.relations.get(id).filter(|relation| relation.is_outside).map(|relation| &relation.target[..])
    }

    fn all(&self) -> impl Iterator<Item = (&str, &Relation)> {
        self.order.iter().filter_map(|id| Some((&id[..], self.relations.get(id)?)))
    }

    /// The name of the part of a kind.
    fn named(&self, kind: &str) -> Option<&str> {
        let mut all = self.all().map(|(_, relation)| relation);
        all.find(|relation| relation.kind == kind && !relation.is_outside)
            .map(|relation| &relation.target[..])
    }
}

/// Where the parts of a file are.
#[derive(Debug)]
pub(crate) enum Store<'d> {
    Zip(Zip<'d>),
    Flat(Parts),
}

impl<'d> Store<'d> {
    pub(crate) fn open(data: &'d [u8], form: Form, budget: &mut Budget) -> Result<Store<'d>, Error> {
        Ok(match form {
            Form::Package => Store::Zip(Zip::open(data, budget)?),
            form => Store::Flat(Parts::of(data, form, budget)?),
        })
    }

    pub(crate) fn names(&self) -> Vec<String> {
        match self {
            Store::Zip(zip) => zip.names().map(str::to_owned).collect(),
            Store::Flat(parts) => parts.names().map(str::to_owned).collect(),
        }
    }

    /// The bytes of a part, and whether they are all there.
    pub(crate) fn part(&self, name: &str, budget: &mut Budget) -> Result<Option<(Vec<u8>, bool)>, Error> {
        match self {
            Store::Zip(zip) => {
                Ok(zip.part(name, budget)?.map(|part| (part.data.into_owned(), part.is_whole)))
            }
            Store::Flat(parts) => {
                let Some(data) = parts.part(name) else { return Ok(None) };
                budget.memory(data.len())?;
                Ok(Some((data.to_vec(), true)))
            }
        }
    }

    fn has(&self, name: &str) -> bool {
        match self {
            Store::Zip(zip) => zip.has(name),
            Store::Flat(parts) => parts.part(name).is_some(),
        }
    }
}

/// A file taken apart.
#[derive(Debug)]
pub(crate) struct Package<'d> {
    store: Store<'d>,
    pub(crate) document: Text,
    pub(crate) styles: String,
    pub(crate) numbering: Text,
    pub(crate) settings: String,
    pub(crate) footnotes: Text,
    pub(crate) endnotes: Text,
    /// Headers and footers by the names that the sections have for them.
    pub(crate) bands: HashMap<String, Text>,
    pub(crate) theme: String,
    /// What is said of its fonts.
    pub(crate) fonts: String,
    /// What is said of the document as a whole.
    pub(crate) info: String,
    /// Something was not there, or not whole.
    pub(crate) is_damaged: bool,
}

impl<'d> Package<'d> {
    pub(crate) fn open(data: &'d [u8], form: Form, budget: &mut Budget) -> Result<Package<'d>, Error> {
        let store = Store::open(data, form, budget)?;
        let mut is_damaged = match &store {
            Store::Zip(zip) if zip.is_locked() => return Err(Error::Protected),
            Store::Zip(zip) => zip.is_mended(),
            Store::Flat(parts) => parts.is_damaged,
        };
        let mut read = |name: &str| -> Result<Option<String>, Error> {
            let Some((data, is_whole)) = store.part(name, budget)? else { return Ok(None) };
            is_damaged |= !is_whole;
            budget.memory(data.len())?;
            Ok(Some(decode(&data).into_owned()))
        };
        let of_all = relations(&mut read, "")?;
        let main = of_all.named("officeDocument").filter(|name| store.has(name));
        let main = main.unwrap_or("word/document.xml").to_owned();
        let text = read(&main)?.filter(|text| is_document(text)).ok_or(Error::NotThisFormat)?;
        let document = Text { text, ..relations(&mut read, &main)? };
        // Without the list of what belongs to what, Word's own names for them.
        let folder = main.rsplit_once('/').map_or("", |(folder, _)| folder);
        let name =
            |kind: &str| document.named(kind).map_or_else(|| format!("{folder}/{kind}.xml"), str::to_owned);
        let mut with_names = |name: &str| -> Result<Text, Error> {
            let Some(text) = read(name)? else { return Ok(Text::default()) };
            Ok(Text { text, ..relations(&mut read, name)? })
        };
        let mut bands = HashMap::new();
        let mut count = 0;
        for (id, relation) in document.all() {
            if matches!(&relation.kind[..], "header" | "footer") && !relation.is_outside {
                count += 1;
                if count <= MOST_BANDS {
                    bands.insert(id.to_owned(), with_names(&relation.target)?);
                }
            }
        }
        let numbering = with_names(&name("numbering"))?;
        let [footnotes, endnotes] = [with_names(&name("footnotes"))?, with_names(&name("endnotes"))?];
        let mut whole = |name: &str| Ok::<_, Error>(read(name)?.unwrap_or_default());
        let styles = whole(&name("styles"))?;
        let settings = whole(&name("settings"))?;
        let theme = whole(&name("theme"))?;
        let fonts = whole(&name("fontTable"))?;
        let info = whole(of_all.named("core-properties").unwrap_or("docProps/core.xml"))?;
        is_damaged |= count > MOST_BANDS;
        Ok(Package {
            store,
            styles,
            numbering,
            settings,
            footnotes,
            endnotes,
            bands,
            theme,
            fonts,
            info,
            document,
            is_damaged,
        })
    }

    /// The bytes of a part, and whether they are all there.
    pub(crate) fn part(&self, name: &str, budget: &mut Budget) -> Result<Option<(Vec<u8>, bool)>, Error> {
        self.store.part(name, budget)
    }

    /// What the file says of fonts, and which have signs in the place of letters, and which do not.
    pub(crate) fn fonts(&self) -> (Vec<Font>, HashMap<String, bool>) {
        let (mut fonts, mut signs) = (Vec::new(), HashMap::new());
        let mut xml = Xml::new(&self.fonts);
        while let Some(event) = xml.next() {
            let Event::Start(e) = event else { continue };
            if e.is(Of::Word, "font") {
                let node = xml.node(e);
                let val = |name: &str| node.child(name).and_then(|n| n.get("val")).map(str::trim);
                let Some(name) = node.get("name").map(str::trim).filter(|name| !name.is_empty()) else {
                    continue;
                };
                if let Some(charset) = val("charset") {
                    signs.insert(name.to_owned(), matches!(charset, "2" | "02"));
                }
                let font = Font {
                    name: name.into(),
                    family: val("family").map(FontFamily::from_word).unwrap_or_default(),
                    is_fixed: match val("pitch") {
                        Some("fixed") => Some(true),
                        Some("variable") => Some(false),
                        _ => None,
                    },
                    other: val("altName").filter(|other| !other.is_empty()).map(Arc::from),
                };
                if font.says_more() {
                    fonts.push(font);
                }
            }
        }
        (fonts, signs)
    }

    /// The fonts for headings and for text in the file's theme, each for the letters of the West, of East Asia and of
    /// complex scripts.
    pub(crate) fn theme_fonts(&self) -> [[Option<String>; 3]; 2] {
        let mut fonts: [[Option<String>; 3]; 2] = Default::default();
        let mut which = None;
        for event in Xml::new(&self.theme) {
            let Event::Start(e) = event else { continue };
            match e.name {
                "majorFont" => which = Some(0),
                "minorFont" => which = Some(1),
                "latin" | "ea" | "cs" if e.of == Of::Drawing => {
                    let script = ["latin", "ea", "cs"].iter().position(|name| *name == e.name);
                    if let (Some(which), Some(script)) = (which, script) {
                        let name = e.get("typeface").filter(|name| !name.trim().is_empty());
                        let font: &mut Option<String> = &mut fonts[which][script];
                        if font.is_none() {
                            *font = name.map(|name| name.trim().to_owned());
                        }
                    }
                }
                _ => {}
            }
        }
        fonts
    }
}

/// Whether a part is the main one of a document of Word.
fn is_document(text: &str) -> bool {
    Xml::new(text)
        .find_map(|event| match event {
            Event::Start(e) => Some(e.name == "document" && matches!(e.of, Of::Word | Of::Other)),
            _ => None,
        })
        .unwrap_or(false)
}

/// What a part names. All that is said of that is the names and not the text.
fn relations(
    read: &mut impl FnMut(&str) -> Result<Option<String>, Error>,
    name: &str,
) -> Result<Text, Error> {
    let (folder, file) = name.rsplit_once('/').unwrap_or(("", name));
    let text = read(&format!("{folder}/_rels/{file}.rels"))?.unwrap_or_default();
    let mut out = Text::default();
    for event in Xml::new(&text) {
        let Event::Start(e) = event else { continue };
        let (Some(id), Some(kind), Some(target)) = (e.get("Id"), e.get("Type"), e.get("Target")) else {
            continue;
        };
        let is_outside = e.get("TargetMode") == Some("External");
        let target = if is_outside { target.to_owned() } else { from_folder(folder, target) };
        let kind = kind.rsplit('/').next().unwrap_or_default().to_owned();
        let relation = Relation { kind, target, is_outside };
        if !out.relations.contains_key(id) {
            out.relations.insert(id.to_owned(), relation);
            out.order.push(id.to_owned());
        }
    }
    Ok(out)
}

/// The name of a part that another one in this folder names.
fn from_folder(folder: &str, target: &str) -> String {
    let mut path: Vec<&str> = if target.starts_with('/') {
        Vec::new()
    } else {
        folder.split('/').filter(|step| !step.is_empty()).collect()
    };
    for step in target.split('/') {
        match step {
            "" | "." => {}
            ".." => _ = path.pop(),
            step => path.push(step),
        }
    }
    plain_name(&path.join("/"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names() {
        assert_eq!(from_folder("word", "styles.xml"), "word/styles.xml");
        assert_eq!(from_folder("word", "/word/Styles.xml"), "word/styles.xml");
        assert_eq!(from_folder("word", "../customXml/item1.xml"), "customxml/item1.xml");
        assert_eq!(from_folder("", "../../word/./document.xml"), "word/document.xml");
    }

    #[test]
    fn the_main_part() {
        let document = "<w:document xmlns:w='http://schemas.openxmlformats.org/wordprocessingml/2006/main'/>";
        assert!(is_document(document) && !is_document("<?xml version='1.0'?><document/>"));
        assert!(!is_document("<worksheet/>") && !is_document(""));
    }
}
