//! Reading: from the parts of a file to a document.

use std::borrow::Cow;
use std::collections::HashMap;
use std::rc::Rc;

use docmeleon_core::{Budget, Error, How, Length, Limits, Losses, Place, What};
use docmeleon_packing::xml::{self, Event, Node, Xml};
use docmeleon_packing::zip::Zip;
use docmeleon_text::{Document, ListId, NoteKind, NoteNumbers, NumbersAgain, PictureId};

use crate::file::{Edition, File, Form};
use crate::first;
use crate::layout::{Layout, NO_FIRST_LINE};
use crate::names::Of;
use crate::units;

mod chars;
mod drawing;
mod list;
mod pages;
mod paras;
mod sheet;
mod story;
mod table;

pub(crate) use list::number_name;
pub(crate) use sheet::USUAL;

use chars::Look;
use pages::Pages;
use paras::Stand;
use sheet::Sheet;
use story::{Flow, Where};

/// Makes a document of a file, and tells what of the file is not in it.
pub fn read(file: &File, limits: &Limits) -> Result<(Document, Losses), Error> {
    let mut budget = Budget::new(limits);
    if file.form() == Form::Flat {
        let (text, is_broken) = text_of(file.bytes(), file.edition(), &mut budget)?;
        let mut reader = Reader::new(budget, None);
        reader.is_first = file.edition() == Edition::OpenOffice1;
        if is_broken {
            reader.lose(What::Damage, How::Dropped);
        }
        reader.part(&text)?;
        return reader.finish();
    }
    let zip = Zip::open(file.bytes(), &mut budget)?;
    if is_locked(&zip, &mut budget)? {
        return Err(Error::Protected);
    }
    let mut parts = Vec::new();
    let mut is_whole = !zip.is_mended();
    // The text last: it needs what is in the others.
    for name in ["meta.xml", "settings.xml", "styles.xml", "content.xml"] {
        let part = zip.part(name, &mut budget)?;
        is_whole &= part.as_ref().map_or(name != "content.xml", |part| part.is_whole);
        parts.push(part);
    }
    let mut texts = Vec::new();
    for part in parts.iter().flatten() {
        let (text, is_broken) = text_of(&part.data, file.edition(), &mut budget)?;
        is_whole &= !is_broken;
        texts.push(text);
    }
    let mut reader = Reader::new(budget, Some(&zip));
    reader.is_first = file.edition() == Edition::OpenOffice1;
    if !is_whole {
        reader.lose(What::Damage, How::Dropped);
    }
    for text in &texts {
        reader.part(text)?;
    }
    reader.finish()
}

/// The text of a part, as OpenDocument has it. `true` if it is of the format before that, and something in it was no XML: nobody can
/// see that any more later on.
fn text_of<'b>(data: &'b [u8], edition: Edition, budget: &mut Budget) -> Result<(Cow<'b, str>, bool), Error> {
    let text = xml::decode(data);
    budget.memory(text.len())?;
    if edition == Edition::OpenDocument {
        return Ok((text, false));
    }
    let (text, is_broken) = first::newer(&text, budget)?;
    Ok((text.into(), is_broken))
}

/// Whether the text needs a password.
fn is_locked(zip: &Zip, budget: &mut Budget) -> Result<bool, Error> {
    if zip.has("encrypted-package") {
        return Ok(true);
    }
    let Some(part) = zip.part("META-INF/manifest.xml", budget)? else { return Ok(zip.is_locked()) };
    let text = xml::decode(&part.data);
    budget.memory(text.len())?;
    budget.work(text.len())?;
    let mut is_content = false;
    for event in Xml::<Of>::new(&text) {
        if let Event::Start(element) = event {
            match element.name {
                "file-entry" => is_content = element.get("full-path") == Some("content.xml"),
                "encryption-data" if is_content => return Ok(true),
                _ => {}
            }
        }
    }
    Ok(false)
}

/// The names of the styles that the numbers of notes have.
#[derive(Clone, Default)]
struct NoteStyles {
    in_text: Option<String>,
    in_note: Option<String>,
}

struct Reader<'a> {
    budget: Budget,
    losses: Losses,
    document: Document,
    package: Option<&'a Zip<'a>>,
    sheet: Sheet<'a>,
    pages: Pages,
    /// The lists of the document by the places of what they were made of, which is kept so that no other gets that place.
    lists: HashMap<usize, (ListId, Rc<Node<'a, Of>>)>,
    /// How wide the labels of a level are, of lists that say it as before 2009.
    label_widths: HashMap<(ListId, usize), Length>,
    /// The lists that count all their levels in one row, and whether that was told.
    in_one_row: HashMap<ListId, bool>,
    /// That for lists without a style, once there is one.
    usual_list: Option<ListId>,
    known_pictures: HashMap<String, Option<PictureId>>,
    note_styles: [NoteStyles; 2],
    /// What the file says of the first number of notes, for which there are two ways to count.
    note_starts: [Option<u32>; 2],
    /// What characters and paragraphs are like that say nothing.
    default_look: Look,
    default_stand: Stand,
    /// Tab stops count from the margin of the page.
    has_loose_tabs: bool,
    /// A tab or a space follows an item of a list also if it has no number or sign.
    shows_end_without_label: bool,
    /// Whether an item of a list begins where its list says, whatever its paragraph says of the first line.
    has_no_first_lines: bool,
    /// The file is of OpenOffice 1: the level of a style for headings is ours, and not said there.
    is_first: bool,
    layout: Layout,
    /// The number of the paragraph that is being read.
    paragraph: u64,
    depth: usize,
}

impl<'a> Reader<'a> {
    fn new(budget: Budget, package: Option<&'a Zip<'a>>) -> Reader<'a> {
        Reader {
            budget,
            losses: Losses::new(),
            document: Document::default(),
            package,
            sheet: Sheet::default(),
            pages: Pages::default(),
            lists: HashMap::new(),
            label_widths: HashMap::new(),
            in_one_row: HashMap::new(),
            usual_list: None,
            known_pictures: HashMap::new(),
            note_styles: Default::default(),
            note_starts: [None; 2],
            default_look: Look::default(),
            default_stand: Stand::default(),
            has_loose_tabs: false,
            shows_end_without_label: false,
            has_no_first_lines: false,
            is_first: false,
            layout: Layout::default(),
            paragraph: 0,
            depth: 0,
        }
    }

    fn lose(&mut self, what: What, how: How) {
        self.losses.add(what, how, Place::Paragraph(self.paragraph));
    }

    /// Goes into something that may have others like it in it. [`Reader::leave`] goes out.
    fn enter(&mut self) -> Result<(), Error> {
        self.depth += 1;
        self.budget.depth(self.depth)
    }

    fn leave(&mut self) {
        self.depth -= 1;
    }

    /// Reads a part, or a file that is all in one.
    fn part(&mut self, text: &'a str) -> Result<(), Error> {
        self.budget.work(text.len())?;
        self.sheet.start_part();
        let mut xml = Xml::<Of>::new(text);
        while let Some(event) = xml.next() {
            let Event::Start(element) = event else { continue };
            match (element.of, element.name) {
                // What is in these is looked at one by one.
                (
                    Of::Office,
                    "document" | "document-content" | "document-styles" | "document-meta"
                    | "document-settings" | "body",
                ) => {}
                (Of::Office, "meta") => self.info(&mut xml)?,
                (Of::Office, "settings") => self.settings(&mut xml),
                (Of::Office, "font-face-decls") => self.fonts(&mut xml, element)?,
                (Of::Office, "styles") => self.styles(&mut xml, true)?,
                (Of::Office, "automatic-styles") => self.styles(&mut xml, false)?,
                (Of::Office, "master-styles") => self.masters(&mut xml)?,
                (Of::Office, "text") => {
                    self.make_styles()?;
                    let mut out = Vec::new();
                    let mut flow = Flow::new(Where::Body);
                    self.blocks(&mut xml, &mut out, &mut flow)?;
                    self.finish_pages(&mut out)?;
                }
                // By its full name: every iterator has a method that is called so.
                _ => Xml::skip(&mut xml),
            }
        }
        if xml.is_broken() {
            self.lose(What::Damage, How::Dropped);
        }
        Ok(())
    }

    fn finish(mut self) -> Result<(Document, Losses), Error> {
        if self.document.sections.is_empty() {
            self.make_styles()?;
            self.finish_pages(&mut Vec::new())?;
        }
        self.layout.has_tabs_from_indent = !self.has_loose_tabs;
        self.layout.keep(&mut self.document);
        Ok((self.document, self.losses))
    }

    fn info(&mut self, xml: &mut Xml<'a, Of>) -> Result<(), Error> {
        let mut keywords: Vec<String> = Vec::new();
        let mut creator = None;
        while let Some(event) = xml.next() {
            let element = match event {
                Event::Start(element) => element,
                Event::End => break,
                Event::Text(_) => continue,
            };
            let text: String = xml.text().chars().filter(|c| !c.is_control()).collect();
            self.budget.memory(text.len() + 50)?;
            let text = Some(text).filter(|text| !text.is_empty());
            let info = &mut self.document.info;
            match (element.of, element.name) {
                (Of::Dc, "title") => info.title = text,
                (Of::Dc, "subject") => info.subject = text,
                (Of::Dc, "description") => info.comment = text,
                (Of::Dc, "creator") => creator = text,
                (Of::Meta, "initial-creator") => info.author = text,
                (Of::Meta, "keyword") => keywords.extend(text),
                (Of::Meta, "user-defined") if text.is_some() => {
                    self.losses.add(What::Info, How::Dropped, Place::Document)
                }
                _ => {}
            }
        }
        let info = &mut self.document.info;
        info.author = info.author.take().or(creator);
        info.keywords = (!keywords.is_empty()).then(|| keywords.join(", "));
        Ok(())
    }

    /// What LibreOffice says of how it lays out the text.
    fn settings(&mut self, xml: &mut Xml<'a, Of>) {
        let depth = xml.depth();
        let mut is_layout = false;
        while xml.depth() >= depth
            && let Some(event) = xml.next()
        {
            let Event::Start(element) = event else { continue };
            match element.get("name") {
                // Without a word they count from the paragraph's own margin.
                Some("TabsRelativeToIndent") => self.has_loose_tabs = xml.text().trim() == "false",
                Some(NO_FIRST_LINE) => self.has_no_first_lines = xml.text().trim() != "false",
                Some("NoNumberingShowFollowBy") => self.shows_end_without_label = units::is_true(&xml.text()),
                Some(name) if element.name == "config-item-set" => {
                    is_layout = name.ends_with("configuration-settings");
                    self.has_no_first_lines |= is_layout && !self.layout.is_said;
                    self.layout.is_said |= is_layout;
                }
                Some(name) if is_layout => {
                    self.layout.take(name, element.get("type").unwrap_or_default(), xml);
                }
                _ => {}
            }
        }
    }

    fn notes_configuration(&mut self, said: &Node<'a, Of>) {
        let kind =
            if said.get("note-class") == Some("endnote") { NoteKind::Endnote } else { NoteKind::Footnote };
        let style = |name: &str| said.get(name).filter(|name| !name.is_empty()).map(str::to_owned);
        self.note_styles[kind as usize] =
            NoteStyles { in_text: style("citation-body-style-name"), in_note: style("citation-style-name") };
        let number = said.get_in(Of::Style, "num-format").and_then(list::number_kind).unwrap_or_default();
        let start = said.get("start-value").and_then(units::whole);
        self.note_starts[kind as usize] = start;
        let numbers = NoteNumbers {
            kind: number,
            // LibreOffice, and OpenOffice before it, say one less than the first number.
            start: start.map_or(1, |start| start.saturating_add(1)),
            again: match said.get("start-numbering-at") {
                Some("chapter") => NumbersAgain::Section,
                Some("page") => NumbersAgain::Page,
                _ => NumbersAgain::Never,
            },
        };
        match kind {
            NoteKind::Footnote => self.document.footnotes = numbers,
            NoteKind::Endnote => self.document.endnotes = numbers,
        }
    }

    /// The number that the first note of a kind shows: by the standard it is the one that the file says, and not one more.
    fn first_citation(&mut self, kind: NoteKind, shown: String) {
        let Some(start) = self.note_starts[kind as usize].take() else { return };
        let numbers = match kind {
            NoteKind::Footnote => &mut self.document.footnotes,
            NoteKind::Endnote => &mut self.document.endnotes,
        };
        let shows = |n: u32| numbers.kind.show(n, None) == shown.trim();
        if start > 0 && shows(start) && !shows(start + 1) {
            numbers.start = start;
        }
    }
}
