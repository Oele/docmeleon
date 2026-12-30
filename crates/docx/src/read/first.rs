//! The XML of Word 2003, from which that in a .docx was made. A file is one XML there, and is turned into the parts of a .docx here, so
//! that there is one reader for both: most names are the same, and what follows is what is not.

use std::borrow::Cow;
use std::collections::{HashMap, HashSet};

use docmeleon_core::{Budget, Error};
use docmeleon_packing::base64;
use docmeleon_packing::xml::{self, Attribute, Vocabulary, escape};

use super::flat::Parts;

/// The addresses of its vocabulary: that of Word 2003, and that of a version of it from before it was for sale.
pub(super) const ADDRESSES: [&str; 2] = [
    "http://schemas.microsoft.com/office/word/2003/wordml",
    "http://schemas.microsoft.com/office/word/2003/2/wordml",
];

/// The vocabularies in such a file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Of {
    None,
    Word,
    /// What Word worked out itself, for programs that do not.
    Hints,
    /// Bookmarks, comments and changes.
    Annotations,
    Vml,
    Office,
    Xml,
    /// Also the marks of others around text.
    Other,
}

impl Vocabulary for Of {
    const NONE: Of = Of::None;

    fn of(address: &str) -> Of {
        match address {
            "" => Of::None,
            address if ADDRESSES.contains(&address) => Of::Word,
            "http://schemas.microsoft.com/office/word/2003/auxHint"
            | "http://schemas.microsoft.com/office/word/2003/2/auxHint" => Of::Hints,
            "http://schemas.microsoft.com/aml/2001/core" => Of::Annotations,
            "urn:schemas-microsoft-com:vml" => Of::Vml,
            "urn:schemas-microsoft-com:office:office" => Of::Office,
            "http://www.w3.org/XML/1998/namespace" => Of::Xml,
            _ => Of::Other,
        }
    }

    fn usual(prefix: &str) -> Of {
        match prefix {
            "w" => Of::Word,
            "wx" => Of::Hints,
            "aml" => Of::Annotations,
            "v" => Of::Vml,
            "o" => Of::Office,
            "xml" => Of::Xml,
            _ => Of::Other,
        }
    }
}

type Xml<'a> = xml::Xml<'a, Of>;
type Element<'a> = xml::Element<'a, Of>;
type Event<'a> = xml::Event<'a, Of>;

/// Elements with other names in a .docx.
const ELEMENTS: [(&str, &str); 21] = [
    ("listPr", "numPr"),
    ("ilfo", "numId"),
    ("listDef", "abstractNum"),
    ("list", "num"),
    ("ilst", "abstractNumId"),
    ("listStyleLink", "numStyleLink"),
    ("listPicBullet", "numPicBullet"),
    ("nfc", "numFmt"),
    ("plt", "multiLevelType"),
    ("supressLineNumbers", "suppressLineNumbers"),
    ("textFlow", "textDirection"),
    ("vmerge", "vMerge"),
    ("hmerge", "hMerge"),
    ("tblRtl", "bidiVisual"),
    ("hlink", "hyperlink"),
    ("asianLayout", "eastAsianLayout"),
    // How the file is laid out.
    ("origWordTableRules", "useSingleBorderforContiguousCells"),
    ("suppressTopSpacingMac5", "suppressSpacingAtTopOfPage"),
    ("truncateFontHeight", "truncateFontHeightsLikeWP6"),
    ("ww6BorderRules", "doNotSuppressParagraphBorders"),
    ("useWord97LineBreakingRules", "useWord97LineBreakRules"),
];

/// Ways to lay a file out that a .docx says if they do not hold, and one that it says if it does.
const OTHER_WAY_ROUND: [(&str, &str); 6] = [
    ("breakWrappedTables", "doNotBreakWrappedTables"),
    ("snapToGridInCell", "doNotSnapToGridInCell"),
    ("dontAllowFieldEndSelect", "selectFldWithFirstOrLastChar"),
    ("wrapTextWithPunct", "doNotWrapTextWithPunct"),
    ("useAsianBreakRules", "doNotUseEastAsianBreakRules"),
    ("dontGrowAutofit", "growAutofit"),
];

/// Attributes with other names in a .docx, beside those that only have a hyphen less.
const ATTRIBUTES: [(&str, &str); 7] = [
    ("fareast", "eastAsia"),
    ("hspace", "hSpace"),
    ("vspace", "vSpace"),
    ("hanchor", "hAnchor"),
    ("vanchor", "vAnchor"),
    ("listDefId", "abstractNumId"),
    ("ilfo", "numId"),
];

/// Attributes that say one word of a few. In a .docx a capital stands where a hyphen is here, and none at the start.
const WORDS: [&str; 11] = [
    "type",
    "leader",
    "fmt",
    "line-rule",
    "h-rule",
    "wrap",
    "x-align",
    "y-align",
    "drop-cap",
    "restart",
    "chap-sep",
];

/// Elements of which that holds for what they say in `val`.
const WITH_WORDS: [&str; 35] = [
    "jc",
    "lvlJc",
    "u",
    "shd",
    "effect",
    "em",
    "highlight",
    "textFlow",
    "textDirection",
    "textAlignment",
    "vAlign",
    "vertAlign",
    "suff",
    "plt",
    "type",
    "numRestart",
    "numFmt",
    "pos",
    "family",
    "pitch",
    "tab",
    "top",
    "left",
    "bottom",
    "right",
    "between",
    "bar",
    "insideH",
    "insideV",
    "tl2br",
    "tr2bl",
    "bdr",
    "view",
    "zoom",
    "characterSpacingControl",
];

/// The kinds of numbers by their codes, with their names in a .docx.
const NUMBERS: [(&str, &str); 14] = [
    ("0", "decimal"),
    ("1", "upperRoman"),
    ("2", "lowerRoman"),
    ("3", "upperLetter"),
    ("4", "lowerLetter"),
    ("5", "ordinal"),
    ("6", "cardinalText"),
    ("7", "ordinalText"),
    ("9", "chicago"),
    ("18", "decimalEnclosedCircle"),
    ("22", "decimalZero"),
    ("23", "bullet"),
    ("57", "numberInDash"),
    ("255", "none"),
];

/// What the file says of itself, with the names in a .docx.
const INFO: [(&str, &str, &str); 5] = [
    ("Title", "dc", "title"),
    ("Subject", "dc", "subject"),
    ("Author", "dc", "creator"),
    ("Keywords", "cp", "keywords"),
    ("Description", "dc", "description"),
];

/// How the address of something in the file itself starts.
const WITHIN: &str = "wordml://";

/// Blanks at both ends of a text count.
const KEPT: &str = " xml:space=\"preserve\"";

/// The vocabularies of the parts.
const NEW_ADDRESSES: &str = " xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\" xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\" xmlns:v=\"urn:schemas-microsoft-com:vml\" xmlns:o=\"urn:schemas-microsoft-com:office:office\" xmlns:cp=\"http://schemas.openxmlformats.org/package/2006/metadata/core-properties\" xmlns:dc=\"http://purl.org/dc/elements/1.1/\"";
const RELATIONS: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";

/// The parts of a .docx that says the same as this file.
pub(super) fn parts(text: &str, budget: &mut Budget) -> Result<Parts, Error> {
    let mut xml = Xml::new(text);
    let mut newer = Newer {
        text,
        made: Vec::new(),
        writing: Vec::new(),
        open: Vec::new(),
        keeps_blanks: false,
        fonts: String::new(),
        notes: 0,
        bands: 0,
        pictures: Parts::default(),
    };
    while let Some(event) = xml.next() {
        match event {
            Event::Start(element) => newer.start(&mut xml, element, budget)?,
            Event::Text(text) => {
                if let Some(at) = newer.writing.last() {
                    budget.memory(text.len())?;
                    escape(&text, &mut newer.made[*at].text);
                }
            }
            Event::End => newer.end(),
        }
    }
    while !newer.open.is_empty() {
        newer.end();
    }
    newer.finish(xml.is_broken(), budget)
}

/// A part, or a piece of one.
#[derive(Debug)]
struct Made {
    name: String,
    /// The element around all of it, and the one around this piece, with what it says.
    root: &'static str,
    text: String,
    /// What it names, and of which that has been said.
    relations: String,
    named: HashSet<String>,
}

/// An element that has not ended.
#[derive(Debug)]
struct Open<'a> {
    /// Its name in the file.
    name: &'a str,
    /// What is written when it ends.
    ends: Option<(&'static str, Cow<'a, str>)>,
    /// A part ends with it.
    is_part: bool,
}

struct Newer<'a> {
    text: &'a str,
    made: Vec<Made>,
    /// The parts that are being written: each stands in the one before it.
    writing: Vec<usize>,
    open: Vec<Open<'a>>,
    /// Blanks count wherever they stand.
    keeps_blanks: bool,
    /// The fonts of text that names none.
    fonts: String,
    notes: usize,
    bands: usize,
    pictures: Parts,
}

/// A word as a .docx has it: without hyphens and capitals at the start.
fn joined(word: &str) -> Cow<'_, str> {
    if !word.contains('-') && !word.starts_with(|first: char| first.is_ascii_uppercase()) {
        return word.into();
    }
    let mut out = String::with_capacity(word.len());
    for (at, part) in word.split('-').enumerate() {
        let (first, rest) = part.split_at(part.chars().next().map_or(0, char::len_utf8));
        out.push_str(&if at == 0 { first.to_ascii_lowercase() } else { first.to_ascii_uppercase() });
        out.push_str(rest);
    }
    out.into()
}

fn say(name: &str, value: &str, out: &mut String) {
    out.push(' ');
    out.push_str(name);
    out.push_str("=\"");
    escape(value, out);
    out.push('"');
}

impl<'a> Newer<'a> {
    fn out(&mut self) -> Option<&mut Made> {
        self.writing.last().map(|at| &mut self.made[*at])
    }

    fn end(&mut self) {
        let Some(open) = self.open.pop() else { return };
        if let (Some((prefix, name)), Some(made)) = (open.ends, self.out()) {
            made.text.push_str("</");
            made.text.push_str(prefix);
            made.text.push(':');
            made.text.push_str(&name);
            made.text.push('>');
        }
        if open.is_part {
            self.writing.pop();
        }
    }

    /// Begins a part, or another piece of it, with the element that is being read.
    fn begin(&mut self, element: &Element<'a>, name: String, root: &'static str) {
        self.writing.push(self.made.len());
        let (text, relations) = (String::new(), String::new());
        self.made.push(Made { name, root, text, relations, named: HashSet::new() });
        self.open.push(Open { name: element.name, ends: None, is_part: true });
    }

    /// Goes on in the element without a word of it.
    fn enter(&mut self, element: &Element<'a>) {
        self.open.push(Open { name: element.name, ends: None, is_part: false });
    }

    fn start(&mut self, xml: &mut Xml<'a>, element: Element<'a>, budget: &mut Budget) -> Result<(), Error> {
        let before = self.out().map_or(0, |made| made.text.len());
        budget.memory(size_of::<Open>())?;
        match self.open.len() {
            0 => {
                self.keeps_blanks = element.get_in(Of::Xml, "space") == Some("preserve");
                self.enter(&element);
            }
            1 => self.on_top(xml, &element, budget)?,
            _ => self.within(xml, &element, budget)?,
        }
        let after = self.out().map_or(0, |made| made.text.len());
        budget.memory(after.saturating_sub(before))
    }

    /// What stands beside the text.
    fn on_top(&mut self, xml: &mut Xml<'a>, element: &Element<'a>, budget: &mut Budget) -> Result<(), Error> {
        let (name, root) = match (element.of, element.name) {
            (Of::Word, "body") => ("word/document.xml", "w:document"),
            (Of::Word, "styles") => ("word/styles.xml", "w:styles"),
            (Of::Word, "lists") => ("word/numbering.xml", "w:numbering"),
            (Of::Word, "fonts") => ("word/fontTable.xml", "w:fonts"),
            (Of::Word, "docPr") => ("word/settings.xml", "w:settings"),
            (Of::Office, "DocumentProperties") => ("docProps/core.xml", "cp:coreProperties"),
            _ => {
                xml.skip();
                return Ok(());
            }
        };
        budget.memory(size_of::<Made>())?;
        self.begin(element, name.to_owned(), root);
        Ok(())
    }

    /// What stands in the text, the styles, the lists and the settings.
    fn within(&mut self, xml: &mut Xml<'a>, element: &Element<'a>, budget: &mut Budget) -> Result<(), Error> {
        let part = self.writing.last().map_or("", |at| self.made[*at].root);
        match (element.of, element.name) {
            (Of::Office, name) if part == "cp:coreProperties" => {
                let known = INFO.iter().find(|(old, ..)| *old == name);
                if let (Some((_, prefix, name)), Some(made)) = (known, self.out()) {
                    made.text.push_str(&format!("<{prefix}:{name}>"));
                    self.open.push(Open {
                        name: element.name,
                        ends: Some((prefix, (*name).into())),
                        is_part: false,
                    });
                } else {
                    xml.skip();
                }
            }
            (Of::Hints, "sect" | "sub-section" | "pBdrGroup") => self.enter(element),
            (Of::Hints, _) => xml.skip(),
            (Of::Annotations, "annotation") => self.annotation(xml, element),
            (Of::Annotations | Of::Other | Of::Xml | Of::None, _) => self.enter(element),
            (Of::Vml | Of::Office, name) => {
                let prefix = if element.of == Of::Vml { "v" } else { "o" };
                self.tag(element, prefix, name.into(), &[]);
            }
            (Of::Word, "defaultFonts") => {
                let mut fonts = String::new();
                self.say_all(element, &[], &mut fonts);
                self.fonts = fonts;
                xml.skip();
            }
            // The lines before notes, in the settings.
            (Of::Word, "footnote" | "endnote") if part == "w:settings" => xml.skip(),
            (Of::Word, "footnote" | "endnote") => self.note(element, budget)?,
            (Of::Word, "hdr" | "ftr") => self.band(element, budget)?,
            (Of::Word, "compat") => self.compat(xml, element, budget)?,
            (Of::Word, "binData") => {
                let start = xml.place();
                let data = base64::decode(&xml.text());
                budget.work(xml.place() - start)?;
                if let Some(name) = element.get("name") {
                    self.pictures.add(&part_of(name), data, budget)?;
                }
            }
            (Of::Word, "hlink") => {
                let mut said = String::new();
                if let Some(to) = element.get("dest") {
                    self.relate("hyperlink", to, &format!("to {to}"), true);
                    say("r:id", &format!("to {to}"), &mut said);
                }
                if let Some(place) = element.get("bookmark") {
                    say("w:anchor", place, &mut said);
                }
                self.write(element, "w", "hyperlink".into(), &said);
            }
            (Of::Word, "pict") => {
                let ahead = &mut xml.clone();
                ahead.skip();
                let within = &self.text[xml.place()..ahead.place()];
                budget.work(within.len())?;
                let name = if within.contains(":OLEObject") { "object" } else { "pict" };
                self.write(element, "w", name.into(), "");
            }
            (Of::Word, "t" | "delText" | "instrText") => {
                let start = xml.place();
                let text = xml.text();
                budget.work(xml.place() - start)?;
                // Where the file does not say it: in one line they are there on purpose.
                let is_said = self.keeps_blanks || element.get_in(Of::Xml, "space") == Some("preserve");
                let is_kept = is_said || !text.contains('\n');
                self.write(element, "w", element.name.into(), if is_kept { KEPT } else { "" });
                if let Some(made) = self.out() {
                    escape(&text, &mut made.text);
                }
                self.end();
            }
            (Of::Word, "nfc") => {
                let number = element.get("val").unwrap_or("0").trim();
                let known = NUMBERS.iter().find(|(code, _)| *code == number);
                let mut said = String::new();
                say("w:val", known.map_or(number, |(_, name)| name), &mut said);
                self.write(element, "w", "numFmt".into(), &said);
            }
            (Of::Word, "style") => {
                let mut said = String::new();
                let kind = element.get("type").unwrap_or("paragraph");
                say("w:type", if kind == "list" { "numbering" } else { kind }, &mut said);
                self.say_all(element, &["type"], &mut said);
                self.write(element, "w", "style".into(), &said);
            }
            (Of::Word, name) => {
                let known = ELEMENTS.iter().find(|(old, _)| *old == name);
                self.tag(element, "w", known.map_or_else(|| joined(name), |(_, new)| (*new).into()), &[]);
            }
        }
        Ok(())
    }

    /// Writes the start of an element with all that it says.
    fn tag(&mut self, element: &Element<'a>, prefix: &'static str, name: Cow<'a, str>, but: &[&str]) {
        let mut said = String::new();
        self.say_all(element, but, &mut said);
        if element.is(Of::Vml, "imagedata")
            && let Some(source) = element.get("src")
        {
            let is_within = source.starts_with(WITHIN);
            let target = if is_within { format!("/{}", part_of(source)) } else { source.to_owned() };
            self.relate("image", &target, source, !is_within);
            say("r:id", source, &mut said);
        }
        self.write(element, prefix, name, &said);
    }

    /// The same with what is said here.
    fn write(&mut self, element: &Element<'a>, prefix: &'static str, name: Cow<'a, str>, said: &str) {
        if let Some(made) = self.out() {
            for part in ["<", prefix, ":", &name, said, ">"] {
                made.text.push_str(part);
            }
        }
        let ends = Some((prefix, name));
        self.open.push(Open { name: element.name, ends, is_part: false });
    }

    fn say_all(&self, element: &Element<'a>, but: &[&str], out: &mut String) {
        for Attribute { of, name, value, .. } in &element.attributes {
            if but.contains(name) {
                continue;
            }
            match of {
                Of::None => say(name, value, out),
                Of::Office => say(&format!("o:{name}"), value, out),
                Of::Word if element.of == Of::Word => {
                    let is_word =
                        WORDS.contains(name) || *name == "val" && WITH_WORDS.contains(&element.name);
                    let is_number = value.starts_with(|first: char| !first.is_ascii_alphabetic());
                    let value = if is_word && !is_number { joined(value) } else { (&**value).into() };
                    let value = if value == "listTab" { "numTab".into() } else { value };
                    let known = ATTRIBUTES.iter().find(|(old, _)| old == name);
                    let new = known.map_or_else(|| joined(name), |(_, new)| (*new).into());
                    say(&format!("w:{new}"), &value, out);
                }
                _ => {}
            }
        }
    }

    /// Says in the part that is being written what a name stands for.
    fn relate(&mut self, kind: &str, target: &str, id: &str, is_outside: bool) {
        let Some(made) = self.out() else { return };
        if !made.named.contains(id) {
            made.named.insert(id.to_owned());
            made.relations.push_str("<Relationship");
            say("Id", id, &mut made.relations);
            say("Type", &format!("{RELATIONS}/{kind}"), &mut made.relations);
            say("Target", target, &mut made.relations);
            made.relations.push_str(if is_outside { " TargetMode=\"External\"/>" } else { "/>" });
        }
    }

    /// Bookmarks, comments and changes are one element with a type.
    fn annotation(&mut self, xml: &mut Xml<'a>, element: &Element<'a>) {
        let mut said = String::new();
        for (of, old, new) in [(Of::Annotations, "id", "w:id"), (Of::Word, "name", "w:name")] {
            if let Some(value) = element.get_in(of, old) {
                say(new, value, &mut said);
            }
        }
        let around = self.open.last().map_or("", |open| open.name);
        let (name, is_all): (Cow<str>, bool) = match element.get_in(Of::Word, "type").unwrap_or_default() {
            "Word.Bookmark.Start" => ("bookmarkStart".into(), true),
            "Word.Bookmark.End" => ("bookmarkEnd".into(), true),
            "Word.Comment" => ("commentReference".into(), true),
            // What it was before.
            "Word.Formatting" => (format!("{around}Change").into(), true),
            "Word.Insertion" => ("ins".into(), false),
            "Word.Deletion" => ("del".into(), false),
            _ => {
                self.enter(element);
                return;
            }
        };
        self.write(element, "w", name, &said);
        if is_all {
            // Its end is passed by with what is in it.
            xml.skip();
            self.end();
        }
    }

    /// A note stands in the text there.
    fn note(&mut self, element: &Element<'a>, budget: &mut Budget) -> Result<(), Error> {
        self.notes += 1;
        budget.memory(size_of::<Made>())?;
        let id = self.notes;
        let is_marked =
            element.get("suppressRef").is_some_and(|value| !matches!(value, "off" | "false" | "0"));
        if let Some(made) = self.out() {
            let mark = if is_marked { " w:customMarkFollows=\"1\"" } else { "" };
            made.text.push_str(&format!("<w:{}Reference{mark} w:id=\"{id}\"/>", element.name));
        }
        let (name, root) = if element.name == "footnote" {
            ("word/footnotes.xml", "w:footnotes")
        } else {
            ("word/endnotes.xml", "w:endnotes")
        };
        self.begin(element, name.to_owned(), root);
        if let Some(made) = self.out() {
            made.text.push_str(&format!("<w:{} w:id=\"{id}\">", element.name));
        }
        if let Some(open) = self.open.last_mut() {
            open.ends = Some(("w", element.name.into()));
        }
        Ok(())
    }

    /// Headers and footers stand in what is said of the pages.
    fn band(&mut self, element: &Element<'a>, budget: &mut Budget) -> Result<(), Error> {
        self.bands += 1;
        budget.memory(size_of::<Made>())?;
        let (kind, root) = if element.name == "hdr" { ("header", "w:hdr") } else { ("footer", "w:ftr") };
        let id = format!("{kind}{}", self.bands);
        self.relate(kind, &format!("{id}.xml"), &id, false);
        let on = element.get("type").filter(|on| *on != "odd").unwrap_or("default");
        if let Some(made) = self.out() {
            made.text.push_str(&format!("<w:{kind}Reference w:type=\"{on}\" r:id=\"{id}\"/>"));
        }
        self.begin(element, format!("word/{id}.xml"), root);
        Ok(())
    }

    /// How the file is laid out, as Word 2003 did.
    fn compat(&mut self, xml: &mut Xml<'a>, element: &Element<'a>, budget: &mut Budget) -> Result<(), Error> {
        let start = xml.place();
        let node = xml.node(element.clone());
        budget.memory((xml.place() - start).saturating_mul(20))?;
        let is_on = |name: &str| {
            let child = node.child(name).map(|child| child.get("val"));
            child.is_some_and(|value| !matches!(value, Some("off" | "false" | "0")))
        };
        let mut ways = String::new();
        for child in node.children.iter().filter(|child| child.of == Of::Word && is_on(child.name)) {
            if !OTHER_WAY_ROUND.iter().any(|(old, _)| *old == child.name) {
                let known = ELEMENTS.iter().find(|(old, _)| *old == child.name);
                ways.push_str(&format!("<w:{}/>", known.map_or(child.name, |(_, new)| new)));
            }
        }
        for (_, new) in OTHER_WAY_ROUND.iter().filter(|(old, _)| !is_on(old)) {
            ways.push_str(&format!("<w:{new}/>"));
        }
        if let Some(made) = self.out() {
            made.text.push_str(&format!("<w:compat>{ways}<w:compatSetting w:name=\"compatibilityMode\" w:uri=\"http://schemas.microsoft.com/office/word\" w:val=\"11\"/></w:compat>"));
        }
        Ok(())
    }

    /// Puts the pieces together.
    fn finish(self, is_damaged: bool, budget: &mut Budget) -> Result<Parts, Error> {
        let mut order: Vec<(&str, &str)> = Vec::new();
        let mut whole: HashMap<&str, (String, String)> = HashMap::new();
        for made in &self.made {
            budget.memory(made.text.len() + made.relations.len())?;
            let (text, relations) = whole.entry(&made.name).or_insert_with(|| {
                order.push((&made.name, made.root));
                Default::default()
            });
            text.push_str(&made.text);
            relations.push_str(&made.relations);
        }
        if !whole.contains_key("word/styles.xml") && !self.fonts.is_empty() {
            order.push(("word/styles.xml", "w:styles"));
        }
        let mut parts = self.pictures;
        parts.is_damaged = is_damaged;
        for (name, root) in order {
            let (text, relations) = whole.remove(name).unwrap_or_default();
            let mut all = format!("<{root}{NEW_ADDRESSES}>");
            let body = root == "w:document";
            if root == "w:styles" && !self.fonts.is_empty() {
                let fonts = format!("<w:rFonts{}/>", self.fonts);
                all.push_str("<w:docDefaults><w:rPrDefault><w:rPr>");
                all.push_str(&fonts);
                all.push_str("</w:rPr></w:rPrDefault></w:docDefaults>");
            }
            all.push_str(if body { "<w:body>" } else { "" });
            all.push_str(&text);
            all.push_str(if body { "</w:body>" } else { "" });
            all.push_str(&format!("</{root}>"));
            parts.add(name, all.into_bytes(), budget)?;
            if !relations.is_empty() {
                let (folder, file) = name.rsplit_once('/').unwrap_or(("", name));
                let all = format!(
                    "<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">{relations}</Relationships>"
                );
                parts.add(&format!("{folder}/_rels/{file}.rels"), all.into_bytes(), budget)?;
            }
        }
        Ok(parts)
    }
}

/// The name of the part for something with this address in the file.
fn part_of(address: &str) -> String {
    let name = address.strip_prefix(WITHIN).unwrap_or(address);
    let name: String = name.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '.').collect();
    format!("word/media/{}", name.trim_start_matches('.'))
}
