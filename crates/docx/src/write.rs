//! From a document to a file, in the Transitional form that Word writes itself.
//!
//! Styles are styles, and text says only what the document says of it, and what Word would make otherwise of its styles: a property
//! that is on in both the paragraph's and the character style is off there.

mod lists;
mod pictures;
mod properties;
mod sections;
mod story;
mod styles;
mod tables;

use std::collections::{BTreeSet, HashMap, HashSet};
use std::sync::Arc;

use docmeleon_core::{Budget, Error, How, Limits, Losses, Place, What};
use docmeleon_packing::xml::escape;
use docmeleon_text::{Document, Info, StyleId};
use docmeleon_word::Lost;
use docmeleon_word::layout::Layout;
use docmeleon_word::read::signs::has_signs;
use docmeleon_word::write::lists::{Counts, Numbers};
use docmeleon_word::write::text::{Names, USUAL_FONT, is_sign};

use crate::File;
use pictures::Media;
use properties::{attribute, font_name, put};
use story::Within;
use styles::Styles;

const HEAD: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n";
/// What a part of the text says of its vocabularies.
const MAIN: &str = "xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\" \
                    xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\" \
                    xmlns:wp=\"http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing\" \
                    xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\" \
                    xmlns:pic=\"http://schemas.openxmlformats.org/drawingml/2006/picture\"";
const RELATIONS: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/";
const PACKAGE: &str = "http://schemas.openxmlformats.org/package/2006/";
const WORD_TYPE: &str = "application/vnd.openxmlformats-officedocument.wordprocessingml.";

/// Writes a document as a file, and says what was lost.
pub fn write(document: &Document, limits: &Limits) -> Result<(File<'static>, Losses), Error> {
    let mut budget = Budget::new(limits);
    let mut lost = Lost::new();
    let mut numbers = Numbers::new(document, lists::MOST);
    let styles = Styles::new(document, &mut numbers, &mut lost, &mut budget)?;
    let mut writer = Writer {
        document,
        layout: Layout::of(document),
        budget,
        losses: Losses::new(),
        lost,
        paragraph: 0,
        depth: 0,
        fields: 0,
        styles,
        numbers,
        fonts: Fonts::default(),
        media: Media::default(),
        names: Names::default(),
        part: Part::default(),
        parts: Vec::new(),
        notes: Default::default(),
        used_notes: 0,
        story: Story::default(),
        style: None,
        is_backward: false,
    };
    writer.tell_all();
    writer.document()?;
    writer.finish()
}

struct Writer<'a> {
    document: &'a Document,
    /// How Word is to lay it out.
    layout: Layout,
    budget: Budget,
    losses: Losses,
    /// What was lost and has not been told yet.
    lost: Lost,
    /// The number of the paragraph being written.
    paragraph: u64,
    /// How deep tables and notes are in each other, and fields.
    depth: usize,
    fields: usize,
    styles: Styles,
    numbers: Numbers,
    fonts: Fonts,
    media: Media,
    names: Names,
    /// The part being written.
    part: Part,
    /// Those that are done, each with its name and its kind.
    parts: Vec<(String, &'static str, Part)>,
    /// The footnotes and the endnotes, and how many there are.
    notes: [(Part, usize); 2],
    used_notes: usize,
    story: Story<'a>,
    /// The style of the paragraph being written, and whether its lines go from right to left.
    style: Option<StyleId>,
    is_backward: bool,
}

/// What is known of the text being written: the main one, a header, a footer or a note.
#[derive(Debug, Default)]
struct Story<'a> {
    within: Within<'a>,
    counts: Counts,
    /// The places with names that have started, with their numbers in the file.
    open: Vec<(Arc<str>, usize)>,
}

/// A part of the file, and what it names.
#[derive(Debug, Default)]
struct Part {
    text: String,
    relations: Relations,
    /// How much of the text is paid for.
    paid: usize,
}

impl Part {
    /// One of text, that starts with this element.
    fn new(root: &str) -> Part {
        Part { text: format!("{HEAD}<w:{root} {MAIN}>"), ..Part::default() }
    }
}

/// What a part names: other parts, and addresses.
#[derive(Debug, Default)]
struct Relations {
    /// The kind, the target, and whether that is outside the file.
    all: Vec<(String, String, bool)>,
    known: HashMap<(String, bool), usize>,
}

impl Relations {
    /// The name for a part or an address.
    fn add(&mut self, kind: &str, target: &str, is_outside: bool) -> String {
        let next = self.all.len() + 1;
        let n = *self.known.entry((target.to_owned(), is_outside)).or_insert(next);
        if n == next {
            self.all.push((kind.to_owned(), target.to_owned(), is_outside));
        }
        format!("rId{n}")
    }

    fn part(&self) -> String {
        let mut out = format!("{HEAD}<Relationships xmlns=\"{PACKAGE}relationships\">");
        for (i, (kind, target, is_outside)) in self.all.iter().enumerate() {
            put!(out, "<Relationship Id=\"rId{}\" Type=\"{kind}\"", i + 1);
            attribute(&mut out, "Target", target);
            out.push_str(if *is_outside { " TargetMode=\"External\"/>" } else { "/>" });
        }
        out.push_str("</Relationships>");
        out
    }
}

/// Which fonts have letters in the text, and which signs that only the font can show.
#[derive(Debug, Default)]
struct Fonts {
    letters: HashSet<Arc<str>>,
    signs: BTreeSet<Arc<str>>,
    /// All that text has.
    used: HashSet<Arc<str>>,
    /// The font for letters whose own one has signs in their place.
    usual: Option<Arc<str>>,
}

/// Whether a font of signs has another sign for a letter.
fn is_letter(c: char) -> bool {
    matches!(c, '\u{21}'..='\u{ff}')
}

impl Fonts {
    /// The font that text is in in the file: another one if its own would show signs for its letters.
    fn of_letters(&mut self, text: &str, font: &Arc<str>, lost: &mut Lost) -> Arc<str> {
        if text.contains(is_sign) {
            self.signs.insert(font.clone());
        }
        let has_letters = text.contains(is_letter);
        if has_letters && has_signs(font) {
            lost.push((What::Font, How::Replaced));
            return self.usual.clone().unwrap_or_else(|| USUAL_FONT.into());
        }
        if !self.used.contains(font) {
            self.used.insert(font.clone());
        }
        if has_letters && !self.letters.contains(font) {
            self.letters.insert(font.clone());
        }
        font.clone()
    }

    /// The part that says what the fonts are like, and which have signs only.
    fn part(&self, document: &Document, lost: &mut Lost) -> Option<String> {
        let of_styles = document.styles.iter().map(|style| &style.chars);
        let of_lists = document.lists.iter().flat_map(|list| &list.levels).map(|level| &level.chars);
        let said = of_styles.chain(of_lists).chain([&document.default_chars]);
        let mut names: BTreeSet<&Arc<str>> = said.filter_map(|chars| chars.font.as_ref()).collect();
        names.extend(self.signs.iter().chain(&self.used).chain(document.fonts.iter().map(|font| &font.name)));
        let known = document.known_fonts();
        let mut taken = HashSet::new();
        let mut out = format!("{HEAD}<w:fonts {MAIN}>");
        let start = out.len();
        for name in names {
            let font = known.get(name);
            let is_signs = self.signs.contains(name) && !self.letters.contains(name);
            if !is_signs && !font.is_known() {
                continue;
            }
            let own = font_name(name);
            if own.is_empty() || !taken.insert(own.clone()) {
                continue;
            }
            out.push_str("<w:font");
            attribute(&mut out, "w:name", &own);
            out.push('>');
            if let Some(other) = &font.other {
                if font_name(other) == **other {
                    out.push_str("<w:altName");
                    attribute(&mut out, "w:val", other);
                    out.push_str("/>");
                } else {
                    lost.push((What::Font, How::Dropped));
                }
            }
            if is_signs {
                out.push_str("<w:charset w:val=\"02\"/>");
            }
            if let Some(family) = font.family.to_word() {
                put!(out, "<w:family w:val=\"{family}\"/>");
            }
            if let Some(is_fixed) = font.is_fixed {
                put!(out, "<w:pitch w:val=\"{}\"/>", if is_fixed { "fixed" } else { "variable" });
            }
            out.push_str("</w:font>");
        }
        (out.len() > start).then(|| out + "</w:fonts>")
    }
}

impl<'a> Writer<'a> {
    fn lose(&mut self, what: What, how: How) {
        self.losses.add(what, how, Place::Paragraph(self.paragraph));
    }

    /// Tells what was lost of the last properties.
    fn tell(&mut self) {
        for (what, how) in self.lost.drain(..) {
            self.losses.add(what, how, Place::Paragraph(self.paragraph));
        }
    }

    /// The same of what holds for the document as a whole.
    fn tell_all(&mut self) {
        for (what, how) in self.lost.drain(..) {
            self.losses.add(what, how, Place::Document);
        }
    }

    /// Counts what was written of the part since the last time.
    fn pay(&mut self) -> Result<(), Error> {
        let part = &mut self.part;
        let written = part.text.len() - std::mem::replace(&mut part.paid, part.text.len());
        self.budget.memory(written)
    }

    fn document(&mut self) -> Result<(), Error> {
        let document = self.document;
        self.fonts.usual = document.default_chars.font.clone().filter(|font| !has_signs(font));
        self.part = Part::new("document");
        self.part.text.push_str("<w:body>");
        let last = document.sections.len().saturating_sub(1);
        for (i, section) in document.sections.iter().enumerate() {
            let ends = self.section(section)?;
            let blocks: Vec<_> = section.blocks.iter().collect();
            self.blocks(&blocks, (i < last).then_some(&ends[..]))?;
            if i == last {
                self.end_story();
                self.part.text.push_str(&ends);
            }
        }
        if document.sections.is_empty() {
            self.part.text.push_str("<w:p/>");
        }
        self.part.text.push_str("</w:body></w:document>");
        if document.notes.len() > self.used_notes {
            self.lose(What::Note, How::Dropped);
        }
        for own in document.own.iter().chain(document.sections.iter().flat_map(|section| &section.own)) {
            if own.format != crate::NAME && own.format != docmeleon_word::NAME {
                self.losses.add(What::Own, How::Dropped, Place::Document);
            }
        }
        Ok(())
    }

    /// Puts all parts together.
    fn finish(mut self) -> Result<(File<'static>, Losses), Error> {
        let document = self.document;
        let settings = self.settings();
        let mut texts = vec![("styles", self.styles.part(document, &mut self.lost)), ("settings", settings)];
        let numbers = lists::part(&self.numbers, &self.styles, document, &mut self.fonts, &mut self.lost);
        texts.extend(numbers.map(|text| ("numbering", text)));
        texts.extend(self.fonts.part(document, &mut self.lost).map(|text| ("fontTable", text)));
        self.tell_all();
        let mut parts = std::mem::take(&mut self.parts);
        parts.extend(
            texts
                .into_iter()
                .map(|(kind, text)| (format!("{kind}.xml"), kind, Part { text, ..Part::default() })),
        );
        for (kind, (mut part, count)) in
            ["footnotes", "endnotes"].into_iter().zip(std::mem::take(&mut self.notes))
        {
            if count > 0 {
                put!(part.text, "</w:{kind}>");
                parts.push((format!("{kind}.xml"), kind, part));
            }
        }
        let mut main = std::mem::take(&mut self.part);
        let mut types = format!(
            "{HEAD}<Types xmlns=\"{PACKAGE}content-types\">\
             <Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/>\
             <Default Extension=\"xml\" ContentType=\"application/xml\"/>"
        );
        for (ending, kind) in self.media.types() {
            put!(types, "<Default Extension=\"{ending}\" ContentType=\"{kind}\"/>");
        }
        put!(
            types,
            "<Override PartName=\"/word/document.xml\" ContentType=\"{WORD_TYPE}document.main+xml\"/>"
        );
        for (name, kind, _) in &parts {
            put!(types, "<Override PartName=\"/word/{name}\" ContentType=\"{WORD_TYPE}{kind}+xml\"/>");
            main.relations.add(&format!("{RELATIONS}{kind}"), name, false);
        }
        let mut root = Relations::default();
        root.add(&format!("{RELATIONS}officeDocument"), "word/document.xml", false);
        let mut files: Vec<(String, Vec<u8>)> = Vec::new();
        if let Some(info) = info(&document.info) {
            let kind = "application/vnd.openxmlformats-package.core-properties+xml";
            put!(types, "<Override PartName=\"/docProps/core.xml\" ContentType=\"{kind}\"/>");
            root.add(&format!("{PACKAGE}relationships/metadata/core-properties"), "docProps/core.xml", false);
            files.push(("docProps/core.xml".to_owned(), info.into_bytes()));
        }
        types.push_str("</Types>");
        let first = [("[Content_Types].xml", types), ("_rels/.rels", root.part())];
        let first = first.map(|(name, text)| (name.to_owned(), text.into_bytes()));
        files.splice(0..0, first);
        parts.insert(0, ("document.xml".to_owned(), "document", main));
        for (name, _, part) in parts {
            if !part.relations.all.is_empty() {
                files.push((format!("word/_rels/{name}.rels"), part.relations.part().into_bytes()));
            }
            files.push((format!("word/{name}"), part.text.into_bytes()));
        }
        // What is packed is not larger than what it is made of.
        self.budget.memory(files.iter().map(|(_, data)| data.len()).sum())?;
        let texts = files.iter().map(|(name, data)| (&name[..], &data[..]));
        let file = File::from_parts(texts.chain(self.media.files()))?;
        Ok((file, self.losses))
    }
}

/// The part with the title and the like, if there is any.
fn info(info: &Info) -> Option<String> {
    let mut out = format!(
        "{HEAD}<cp:coreProperties xmlns:cp=\"{PACKAGE}metadata/core-properties\" \
         xmlns:dc=\"http://purl.org/dc/elements/1.1/\">"
    );
    let before = out.len();
    for (name, says) in [
        ("dc:title", &info.title),
        ("dc:subject", &info.subject),
        ("dc:creator", &info.author),
        ("cp:keywords", &info.keywords),
        ("dc:description", &info.comment),
    ] {
        if let Some(says) = says {
            put!(out, "<{name}>");
            escape(says, &mut out);
            put!(out, "</{name}>");
        }
    }
    let has_some = out.len() > before;
    out.push_str("</cp:coreProperties>");
    has_some.then_some(out)
}
