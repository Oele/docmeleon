//! From a file to a document.

mod drawing;
mod events;
mod lists;
pub(crate) mod package;
mod paragraphs;
pub(crate) mod properties;
pub(crate) mod sections;
mod story;
pub(crate) mod styles;
mod tables;

use std::collections::HashMap;

use docmeleon_core::{Budget, Error, How, Length, Limits, Losses, Place, What};
use docmeleon_text::{Document, NoteKind};
use docmeleon_word::Lost;
use docmeleon_word::read::room::settle;

use crate::File;
use crate::names::{Event, Node, Of, Xml};
use drawing::Pictures;
use events::Events;
use lists::Lists;
use package::Package;
use properties::Names;
use story::At;
use styles::Sheet;

/// Reads a file into a document, and says what was lost.
pub fn read(file: &File, limits: &Limits) -> Result<(Document, Losses), Error> {
    let mut budget = Budget::new(limits);
    let package = Package::open(file.data(), &mut budget)?;
    let mut reader = Reader::new(&package, budget)?;
    reader.body()?;
    settle(&mut reader.document, &mut reader.budget, &mut |_, _| {})?;
    Ok((reader.document, reader.losses))
}

/// The character at U+F000 and up for a code of a font with signs.
fn sign(c: char) -> char {
    match c {
        '\u{21}'..='\u{ff}' => char::from_u32(0xf000 + u32::from(c)).unwrap_or(c),
        c => c,
    }
}

struct Reader<'p> {
    package: &'p Package<'p>,
    budget: Budget,
    losses: Losses,
    /// What the last elements said that is lost, and has not been told yet.
    lost: Lost,
    document: Document,
    names: Names,
    sheet: Sheet,
    lists: Lists,
    pictures: Pictures,
    /// The notes by their names in the file, each at its start.
    notes: HashMap<(NoteKind, String), Events<'p>>,
    /// The sides of tables stand out by the room in their cells, as before Word 2013.
    has_tables_out: bool,
    /// How wide the text of each section is.
    widths: Vec<Length>,
    /// What the text ends with.
    last_section: Option<Node<'p>>,
    /// How many paragraphs have ended.
    count: u64,
    at: At<'p>,
}

impl<'p> Reader<'p> {
    fn new(package: &'p Package<'p>, mut budget: Budget) -> Result<Reader<'p>, Error> {
        let mut names = Names::new(package);
        let mut document = Document::default();
        let mut lost = Lost::new();
        let mut lists = Lists::read(&package.numbering.text, &mut names, &mut lost, &mut budget)?;
        let sheet =
            Sheet::read(&package.styles, &mut names, &mut lists, &mut document, &mut lost, &mut budget)?;
        let mut reader = Reader {
            package,
            budget,
            losses: Losses::new(),
            lost,
            document,
            names,
            sheet,
            lists,
            pictures: Pictures::default(),
            notes: HashMap::new(),
            has_tables_out: true,
            widths: Vec::new(),
            last_section: None,
            count: 0,
            at: At::new(&package.document, Length::ZERO, true),
        };
        for (what, how) in std::mem::take(&mut reader.lost) {
            reader.losses.add(what, how, Place::Document);
        }
        if package.is_damaged {
            reader.losses.add(What::Damage, How::Dropped, Place::Document);
        }
        reader.info();
        reader.settings();
        reader.survey()?;
        reader.find_notes()?;
        Ok(reader)
    }

    /// Counts something as lost, at the paragraph that is being read.
    fn lose(&mut self, what: What, how: How) {
        self.losses.add(what, how, Place::Paragraph(self.count));
    }

    /// Tells what the last elements said that is lost.
    fn tell(&mut self) {
        for (what, how) in self.lost.drain(..) {
            self.losses.add(what, how, Place::Paragraph(self.count));
        }
    }

    fn info(&mut self) {
        let mut xml = Xml::new(&self.package.info);
        while let Some(event) = xml.next() {
            let Event::Start(e) = event else { continue };
            let info = &mut self.document.info;
            let place = match (e.of, e.name) {
                (Of::Dublin, "title") => &mut info.title,
                (Of::Dublin, "subject") => &mut info.subject,
                (Of::Dublin, "creator") => &mut info.author,
                (Of::Dublin, "description") => &mut info.comment,
                (Of::Core, "keywords") => &mut info.keywords,
                _ => continue,
            };
            *place = Some(xml.text()).filter(|text| !text.is_empty());
        }
    }

    fn find_notes(&mut self) -> Result<(), Error> {
        for (kind, part) in
            [(NoteKind::Footnote, &self.package.footnotes), (NoteKind::Endnote, &self.package.endnotes)]
        {
            self.budget.work(part.text.len())?;
            let mut xml = Events::new(&part.text);
            while let Some(event) = xml.next() {
                let Event::Start(e) = event else { continue };
                if e.is(Of::Word, "footnote") || e.is(Of::Word, "endnote") {
                    // The line between the text and the notes is one too.
                    if e.get("type").is_none_or(|kind| kind == "normal")
                        && let Some(id) = e.get("id")
                    {
                        self.budget.memory(size_of::<Events>() + 512)?;
                        self.notes.insert((kind, id.to_owned()), xml.clone());
                    }
                    xml.skip();
                }
            }
        }
        Ok(())
    }

    fn body(&mut self) -> Result<(), Error> {
        let width = self.width_of_section(0);
        let part = &self.package.document;
        let mut xml = Events::new(&part.text);
        let blocks = self.walk(&mut xml, part, width, true)?;
        if xml.is_broken() {
            self.lose(What::Damage, How::Approximated);
        }
        let last = self.last_section.take();
        if last.is_some() || !blocks.is_empty() || self.document.sections.is_empty() {
            let mut section = self.section(last.as_ref())?;
            section.blocks = blocks;
            self.document.sections.push(section);
        }
        Ok(())
    }
}
