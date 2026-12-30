//! From a file of Applix Words to a document.

use std::collections::{HashMap, HashSet};
use std::ops::Range;

use docmeleon_core::{Budget, Error, How, Length, Limits, Losses, Place, What};
use docmeleon_text::{
    Bands, Block, Document, NoteNumbers, Paragraph, Section, SectionStart, Style, StyleKind,
};

use crate::fields::Method;
use crate::file::File;
use crate::looks::{Colors, Look, Styles, Told};
use crate::pages::{Band, Four, Globals, bands, numbers, section};
use crate::syntax::{Kind, Statement, statements};

/// Behind a paragraph's own tab stops. The program's own number is not told.
const DEFAULT_TAB: Length = Length::points(36);

/// Reads the document in a file, and says what of it the document does not have.
pub fn read(file: &File<'_>, limits: &Limits) -> Result<(Document, Losses), Error> {
    let mut budget = Budget::new(limits);
    let (all, broken) = statements(file.data(), &mut budget)?;
    let globals = all.iter().find(|one| one.kind == Kind::Globals).map(Globals::of).unwrap_or_default();
    let mut colors = Colors::default();
    for color in all.iter().filter(|one| one.kind == Kind::Color) {
        colors.take(color, &mut budget)?;
    }
    let styles = Styles::new(&all, &colors, globals.level, &mut budget)?;
    let mut reader = Reader {
        parts: Parts::new(&all, &mut budget)?,
        all: &all,
        document: Document { default_tab: Some(DEFAULT_TAB), ..Document::default() },
        losses: Losses::new(),
        budget,
        colors,
        styles,
        level: globals.level,
        is_in_note: false,
        named: HashSet::new(),
        has_page_number: false,
    };
    if let Some(place) = broken {
        reader.lose(What::Damage, How::Dropped, place);
    }
    reader.sheet();
    reader.facts();
    reader.sections(&globals)?;
    Ok((reader.document, reader.losses))
}

/// Where in the file's statements its parts are, by their names.
#[derive(Default)]
struct Parts<'a> {
    flow: Option<Range<usize>>,
    bands: HashMap<&'a str, Range<usize>>,
    notes: HashMap<&'a str, Range<usize>>,
    glossaries: HashMap<&'a str, Range<usize>>,
    /// The places that links go to.
    targets: HashSet<String>,
}

impl<'a> Parts<'a> {
    fn new(all: &'a [Statement], budget: &mut Budget) -> Result<Parts<'a>, Error> {
        let mut parts = Parts::default();
        let mut open: Vec<(Kind, usize)> = Vec::new();
        budget.memory(all.len() / 8 * size_of::<(&str, Range<usize>)>())?;
        for (at, one) in all.iter().enumerate() {
            let start = match one.kind {
                Kind::StartFlow | Kind::StartBand | Kind::StartNote | Kind::StartGlossary => {
                    budget.memory(size_of::<(Kind, usize)>())?;
                    open.push((one.kind, at));
                    continue;
                }
                Kind::EndFlow => Kind::StartFlow,
                Kind::EndBand => Kind::StartBand,
                Kind::EndNote => Kind::StartNote,
                Kind::EndGlossary => Kind::StartGlossary,
                Kind::Text => {
                    if let Some(text) = one.text().filter(|text| text.contains("hyper_target"))
                        && let Method::Target(name) = Method::of(text)
                    {
                        budget.memory(size_of::<String>() + name.len())?;
                        parts.targets.insert(name);
                    }
                    continue;
                }
                Kind::Marker => {
                    let name = one.text().unwrap_or_default();
                    budget.memory(size_of::<String>() + name.len())?;
                    parts.targets.insert(name.to_owned());
                    continue;
                }
                _ => continue,
            };
            // What has no end of its own ends here too.
            while let Some((kind, from)) = open.pop() {
                parts.add(kind, all, from + 1..at, budget)?;
                if kind == start {
                    break;
                }
            }
        }
        for (kind, from) in open {
            parts.add(kind, all, from + 1..all.len(), budget)?;
        }
        Ok(parts)
    }

    fn add(
        &mut self,
        kind: Kind,
        all: &'a [Statement],
        range: Range<usize>,
        budget: &mut Budget,
    ) -> Result<(), Error> {
        budget.memory(size_of::<(&str, Range<usize>)>())?;
        let name = all[range.start - 1].text().unwrap_or_default();
        match kind {
            Kind::StartFlow => _ = self.flow.get_or_insert(range),
            Kind::StartBand => _ = self.bands.insert(name, range),
            Kind::StartNote => _ = self.notes.insert(name, range),
            _ => _ = self.glossaries.insert(name, range),
        }
        Ok(())
    }
}

pub(crate) struct Reader<'a> {
    pub(crate) all: &'a [Statement],
    parts: Parts<'a>,
    pub(crate) document: Document,
    losses: Losses,
    pub(crate) budget: Budget,
    pub(crate) colors: Colors,
    pub(crate) styles: Styles,
    /// How much further a level is from the margin.
    pub(crate) level: i32,
    /// It reads the text of a note, which has no notes of its own.
    pub(crate) is_in_note: bool,
    /// The places that have been marked: a name is there once.
    pub(crate) named: HashSet<String>,
    pub(crate) has_page_number: bool,
}

impl<'a> Reader<'a> {
    pub(crate) fn lose(&mut self, what: What, how: How, place: usize) {
        self.losses.add(what, how, Place::Byte(place as u64));
    }

    pub(crate) fn tell(&mut self, told: Told, place: usize) {
        for (is_told, what) in [
            (told.letters, What::CharacterFormat),
            (told.paragraph, What::ParagraphFormat),
            (told.table, What::Table),
        ] {
            if is_told {
                self.lose(what, How::Approximated, place);
            }
        }
        if told.change {
            self.lose(What::Revision, How::Dropped, place);
        }
    }

    pub(crate) fn has_target(&self, name: &str) -> bool {
        self.parts.targets.contains(name)
    }

    /// The text of the note with this name.
    pub(crate) fn note_text(&mut self, name: &str) -> Result<Option<Vec<Block>>, Error> {
        let Some(range) = self.parts.notes.get(name).cloned().filter(|_| !self.is_in_note) else {
            return Ok(None);
        };
        self.is_in_note = true;
        let blocks = self.blocks(range);
        self.is_in_note = false;
        blocks.map(Some)
    }

    /// The styles, and what holds where nothing is said: the first style, from which all others come.
    fn sheet(&mut self) {
        let base = self.styles.all.first().map(|style| style.look.clone()).unwrap_or_default();
        self.document.default_chars = base.chars.clone();
        let mut told = Vec::new();
        for style in &self.styles.all {
            let parent = self.styles.look(style.parent);
            let chars = if style.parent.is_some() { &parent.chars } else { &base.chars };
            let paras = if style.parent.is_some() { parent.paras.clone() } else { Look::default().paras };
            told.push(style.told);
            self.document.styles.push(Style {
                name: style.name.clone(),
                kind: StyleKind::Paragraph,
                based_on: style.parent,
                next: style.next,
                chars: style.look.chars.without(chars),
                paras: style.look.paras.without(&paras),
                item: None,
                own: Vec::new(),
            });
        }
        let places: Vec<usize> =
            self.all.iter().filter(|one| one.kind == Kind::Style).map(|one| one.place).collect();
        for (told, place) in told.into_iter().zip(places) {
            self.tell(told, place);
        }
    }

    /// What the document says of itself, its language, and how its notes are numbered.
    fn facts(&mut self) {
        let all = self.all;
        let value = |name: &str| {
            let mut variables = all.iter().filter(|one| one.kind == Kind::Variable);
            variables.find(|one| one.text() == Some(name)).and_then(|one| one.items.get(1))
        };
        let text = |name: &str| {
            value(name)
                .filter(|item| item.is_text)
                .map(|item| item.word.trim())
                .filter(|text| !text.is_empty())
        };
        let clean = |text: &str| text.chars().filter(|c| !c.is_control()).collect::<String>();
        self.document.info.title = text("HtmlTitle@").or_else(|| text("title@")).map(clean);
        self.document.info.author = text("CreationUser$").map(clean);
        // Most documents in all languages say 1, which is English.
        let language = value("Language@").and_then(|item| match item.word.as_str() {
            "2" => Some("de-DE"),
            "3" => Some("fr-FR"),
            _ => None,
        });
        self.document.default_chars.language = language.map(Into::into);
        let count = |name: &str| {
            let mut series = all.iter().filter(|one| one.kind == Kind::Series);
            let series = series.find(|one| one.text() == Some(name));
            let kind = series.and_then(|one| one.items.get(1)).and_then(|item| item.word.parse().ok());
            NoteNumbers { kind: numbers(kind.unwrap_or(0)), ..NoteNumbers::default() }
        };
        self.document.footnotes = count("Footnote$");
        self.document.endnotes = count(if all.iter().any(|one| one.text() == Some("FootnoteEndDoc$")) {
            "FootnoteEndDoc$"
        } else {
            "Endnote$"
        });
    }

    /// The text. A section stands behind the text that it is of.
    fn sections(&mut self, globals: &Globals) -> Result<(), Error> {
        let all = self.all;
        let has_text = |range: &Range<usize>| all[range.clone()].iter().any(|one| one.kind == Kind::Text);
        let flow = self.parts.flow.clone().filter(has_text);
        // A file with help for a program has no text of its own: what is shown is in a glossary.
        let flow = flow.or_else(|| self.parts.glossaries.get("helpGlossary@").cloned());
        let flow = flow.or_else(|| self.parts.flow.clone()).unwrap_or(0..0);
        let mut start = flow.start;
        let mut said: Vec<[Four; 2]> = Vec::new();
        let ends = flow.clone().filter(|&at| all[at].kind == Kind::Section).collect::<Vec<_>>();
        for end in ends {
            self.budget.memory(size_of::<Section>())?;
            let mut section = section(&all[end], globals);
            if self.document.sections.is_empty() {
                section.start = SectionStart::Page;
            }
            section.blocks = self.blocks(start..end)?;
            said.push([bands(&all[end], "Header"), bands(&all[end], "Footer")]);
            self.document.sections.push(section);
            if let Some(item) = all[end].item("sectNumFmt")
                && item.number() != Some(-1)
                && self.has_page_number
            {
                self.lose(What::Section, How::Approximated, all[end].place);
            }
            start = end + 1;
        }
        let rest = self.blocks(start..flow.end)?;
        match self.document.sections.last_mut() {
            Some(last) => last.blocks.extend(rest),
            None => self.document.sections.push(Section { blocks: rest, ..Section::default() }),
        }
        self.document.mirrored_margins = globals.has_facing_pages;
        self.bands(&said)?;
        for section in &mut self.document.sections {
            if section.blocks.is_empty() {
                section.blocks.push(Block::Paragraph(Paragraph::default()));
            }
        }
        Ok(())
    }

    /// Reads the headers and the footers of all sections.
    fn bands(&mut self, said: &[[Four; 2]]) -> Result<(), Error> {
        let differs = |four: &Four| four.even.as_ref().is_some_and(|even| *even != four.odd);
        self.document.even_pages_differ = said.iter().flatten().any(differs);
        for (at, both) in said.iter().enumerate() {
            let is_other = |four: &Four| four.first.as_ref().is_some_and(|first| *first != four.odd);
            let has_first = both.iter().any(is_other);
            self.document.sections[at].first_page_differs = has_first;
            for (is_footer, four) in both.iter().enumerate() {
                let other = self.band(&four.odd, at == 0)?;
                let first = match (&four.first, has_first) {
                    (_, false) => None,
                    (None, true) => other.clone(),
                    (Some(first), true) => self.band(first, at == 0)?,
                };
                let even = match (&four.even, self.document.even_pages_differ) {
                    (_, false) => None,
                    (None, true) => other.clone(),
                    (Some(even), true) => self.band(even, at == 0)?,
                };
                if matches!(four.last, Some(Band::Named(_) | Band::Glossary(_)))
                    && four.last.as_ref() != Some(&four.odd)
                {
                    self.lose(What::Header, How::Dropped, 0);
                }
                let bands = Bands { other, first, even };
                let section = &mut self.document.sections[at];
                *(if is_footer == 1 { &mut section.footers } else { &mut section.headers }) = bands;
            }
        }
        Ok(())
    }

    /// The text of a header or a footer; nothing if it is that of the section before.
    fn band(&mut self, band: &Band, is_first: bool) -> Result<Option<Vec<Block>>, Error> {
        let range = match band {
            Band::Inherited => None,
            // What none has before it is empty by itself.
            Band::None => return Ok((!is_first).then(|| vec![Block::Paragraph(Paragraph::default())])),
            Band::Named(name) => self.parts.bands.get(name.as_str()).cloned(),
            Band::Glossary(name) => self.parts.glossaries.get(name.as_str()).cloned(),
        };
        range.map(|range| self.blocks(range)).transpose()
    }
}
