//! From a file to a document.

use std::collections::HashMap;
use std::rc::Rc;

use docmeleon_core::{Budget, Error, How, Length, Limits, Losses, Place, What};
use docmeleon_packing::xml::{Element, Event, Xml};
use docmeleon_text::{Document, Info, PictureId};

use crate::file::File;
use crate::names::{Names, Of};
use crate::props::{LOST, Said, language, value};

mod lists;
mod pages;
mod pictures;
mod story;
mod styles;
mod tables;

use lists::Lists;
use pages::Pages;
use story::Bookmarks;
use styles::Styles;

/// The room for text on a page whose size is not known: that of letter paper with an inch at each side.
const USUAL_ROOM: Length = Length::points(468);

/// Makes a document of a file, and says what of the file is not in it.
pub fn read(file: &File, limits: &Limits) -> Result<(Document, Losses), Error> {
    let mut budget = Budget::new(limits);
    let text = file.text(&mut budget)?;
    // It is read twice: first for what is said of the text, then for the text itself.
    budget.work(text.len().saturating_mul(2))?;
    let mut reader = Reader::new(budget);
    reader.survey(&text)?;
    reader.sections(&text)?;
    reader.finish()
}

struct Reader<'a> {
    budget: Budget,
    losses: Losses,
    document: Document,
    /// Texts with properties that were read before: most stand in a file many times.
    said: HashMap<String, Rc<Said>>,
    styles: Styles,
    lists: Lists,
    pages: Pages,
    /// The pictures and other data that the file has at its end, by their names, and those that were read.
    data: HashMap<String, Data<'a>>,
    pictures: HashMap<String, Option<PictureId>>,
    bookmarks: Bookmarks,
    /// Where in the file it is.
    place: usize,
}

/// Data with a name.
struct Data<'a> {
    kind: String,
    is_base64: bool,
    /// The file from there on.
    from: Xml<'a, Of>,
}

impl<'a> Reader<'a> {
    fn new(budget: Budget) -> Reader<'a> {
        Reader {
            budget,
            losses: Losses::new(),
            document: Document::default(),
            said: HashMap::new(),
            styles: Styles::default(),
            lists: Lists::default(),
            pages: Pages::default(),
            data: HashMap::new(),
            pictures: HashMap::new(),
            bookmarks: Bookmarks::default(),
            place: 0,
        }
    }

    fn lose(&mut self, what: What, how: How) {
        self.losses.add(what, how, Place::Byte(self.place as u64));
    }

    /// Reads properties, and tells what of them is lost.
    fn said(&mut self, text: &str) -> Result<Rc<Said>, Error> {
        let said = match self.said.get(text) {
            Some(said) => said.clone(),
            None => {
                let said = Rc::new(Said::of(text));
                // Twice the text: the names and lists in it are no longer than that.
                self.budget.memory(3 * text.len() + 2 * size_of::<Said>())?;
                self.said.insert(text.to_owned(), said.clone());
                said
            }
        };
        for (what, is_lost) in LOST.into_iter().zip(said.has_lost) {
            if is_lost {
                self.lose(what, How::Dropped);
            }
        }
        Ok(said)
    }

    /// Goes through all but the text.
    fn survey(&mut self, text: &'a str) -> Result<(), Error> {
        let mut xml = Xml::<Of>::new(text);
        let mut found = Vec::new();
        while let Some(event) = xml.next() {
            let Event::Start(element) = event else { continue };
            match element.known() {
                "abiword" | "awml" => self.root(&element),
                "section" => Xml::skip(&mut xml),
                "m" => {
                    let text = xml.text();
                    self.info(element.attr("key").unwrap_or_default(), &text)?;
                }
                "s" => {
                    let size = element.attributes.iter().map(|a| a.value.len()).sum::<usize>();
                    self.budget.memory(size + 2 * size_of::<Element<Of>>())?;
                    found.push(element);
                }
                "l" => self.list(&element)?,
                "pagesize" => self.pages.paper(&element),
                "d" => {
                    let name = element.attr("name").unwrap_or_default().to_owned();
                    let kind = element.attr("mime-type").unwrap_or_default().to_owned();
                    self.budget.memory(2 * (name.len() + kind.len()) + 4 * size_of::<Data>() + 256)?;
                    // The oldest files say nothing, and have base64.
                    let is_base64 = element.attr("base64") != Some("no");
                    self.data.entry(name).or_insert(Data { kind, is_base64, from: xml.clone() });
                }
                _ => {}
            }
        }
        if xml.is_broken() {
            self.losses.add(What::Damage, How::Approximated, Place::Document);
        }
        self.make_styles(&found)
    }

    /// What holds for all of the document.
    fn root(&mut self, element: &Element<Of>) {
        let Some(props) = element.attr("props") else { return };
        self.styles.usual_language = value(props, "lang").and_then(language);
        self.styles.is_right_to_left = value(props, "dom-dir") == Some("rtl");
        self.document.footnotes = pages::note_numbers(props, "document-footnote-");
        self.document.endnotes = pages::note_numbers(props, "document-endnote-");
    }

    fn info(&mut self, key: &str, text: &str) -> Result<(), Error> {
        let Info { title, subject, author, keywords, comment } = &mut self.document.info;
        let place = match key {
            "dc.title" => title,
            "dc.subject" => subject,
            "dc.creator" => author,
            "abiword.keywords" => keywords,
            "dc.description" => comment,
            // What programs say of the file.
            "dc.format" | "dc.language" | "dc.date" => return Ok(()),
            _ if key.starts_with("abiword.") || key.starts_with("meta:") => return Ok(()),
            _ if text.trim().is_empty() => return Ok(()),
            _ => {
                self.lose(What::Info, How::Dropped);
                return Ok(());
            }
        };
        let text = text.trim();
        self.budget.memory(2 * text.len())?;
        let text: String = text.chars().filter(|c| !c.is_control() || matches!(c, '\n' | '\t')).collect();
        if !text.is_empty() {
            place.get_or_insert(text);
        }
        Ok(())
    }

    fn finish(mut self) -> Result<(Document, Losses), Error> {
        self.finish_pages()?;
        self.end_bookmarks();
        Ok((self.document, self.losses))
    }
}
