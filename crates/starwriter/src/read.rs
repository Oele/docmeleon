//! From a file to a document.

use std::collections::HashMap;

use docmeleon_core::{Budget, Color, Error, How, Length, Limits, Losses, Place, What};
use docmeleon_text::{
    Alignment, Block, Borders, Capitals, CharProps, Counter, Document, LineSpacing, ListId, NumberKind,
    ParaProps, Paragraph, PictureId, Position, Strike, Style, StyleId, StyleKind, Underline,
};

use crate::attributes::{self, Look, NewPage, Taken, With, id};
use crate::bytes::{Bytes, Records};
use crate::fields::{self, Counts};
use crate::file::{File, Parts, Version};
use crate::frames::{Anchor, Frame};
use crate::info;
use crate::letters::{self, Names};
use crate::lists::{self, Numbering};
use crate::pages::{self, PageStyle};
use crate::pool::{Attribute, Stored, pool};

/// How far tab stops are apart if a file does not say it.
const USUAL_TAB: Length = Length::twips(709);

/// Reads the document in a file, and says what of it the document does not have.
pub fn read(file: &File<'_>, limits: &Limits) -> Result<(Document, Losses), Error> {
    let mut budget = Budget::new(limits);
    budget.work(file.data().len())?;
    let parts = file.parts(&mut budget)?;
    let (pages, page_names, pages_are_broken) = pages::styles(&parts.pages);
    let mut reader = Reader {
        parts: &parts,
        version: parts.version,
        plain: (plain_chars(), plain_paras()),
        names: Names::default(),
        page_names,
        pages,
        styles: Vec::new(),
        by_name: [HashMap::new(), HashMap::new()],
        numberings: HashMap::new(),
        headings: None,
        rule: None,
        lists: HashMap::new(),
        begins_rule: false,
        counts: [None; 3],
        users: HashMap::new(),
        bookmarks: Vec::new(),
        sequences: HashMap::new(),
        pictures: HashMap::new(),
        counter: Counter::new(),
        document: Document::default(),
        losses: Losses::new(),
        budget,
        paragraph: 0,
        depth: 0,
    };
    if pages_are_broken || !parts.is_whole {
        reader.damage();
    }
    reader.document()?;
    Ok((reader.document, reader.losses))
}

pub(crate) struct Reader<'a> {
    pub(crate) parts: &'a Parts<'a>,
    pub(crate) version: Version,
    /// What is so where nothing is said.
    pub(crate) plain: (CharProps, ParaProps),
    /// The names of the stream that is read, and those of the one with the pages.
    pub(crate) names: Names,
    pub(crate) page_names: Names,
    pub(crate) pages: Vec<PageStyle<'a>>,
    pub(crate) styles: Vec<Styled>,
    /// The styles of paragraphs, and those of characters.
    by_name: [HashMap<String, usize>; 2],
    /// The numberings of StarWriter 5 by their names.
    pub(crate) numberings: HashMap<String, Numbering>,
    pub(crate) headings: Option<Numbering>,
    /// The numbering that holds from here on, in the versions before that.
    pub(crate) rule: Option<Numbering>,
    /// The lists of the document that are made already.
    pub(crate) lists: HashMap<Numbering, ListId>,
    /// No paragraph has had a number of it yet: a rule stands where numbers begin, and they begin anew there.
    pub(crate) begins_rule: bool,
    pub(crate) counts: Counts,
    /// What fields of the user show.
    pub(crate) users: HashMap<u16, String>,
    pub(crate) bookmarks: Vec<String>,
    /// How far numbers have come that the text counts itself, as those of figures.
    pub(crate) sequences: HashMap<String, u32>,
    pub(crate) pictures: HashMap<String, Option<PictureId>>,
    pub(crate) counter: Counter,
    pub(crate) document: Document,
    pub(crate) losses: Losses,
    pub(crate) budget: Budget,
    pub(crate) paragraph: u64,
    /// How many texts the one that is read stands in.
    pub(crate) depth: usize,
}

/// A style of the file.
#[derive(Clone, Debug)]
pub(crate) struct Styled {
    pub(crate) id: StyleId,
    /// What it, those that it is based on and the document come to.
    pub(crate) look: Look,
    /// What it says itself, which is all that counts of a style for characters.
    pub(crate) own: Look,
    /// The level of a heading, counted from 0.
    pub(crate) level: Option<u8>,
}

/// What holds for a whole text.
#[derive(Clone, Debug)]
pub(crate) struct Flow {
    /// The main text, and no header, frame or cell.
    pub(crate) is_main: bool,
    /// How wide it is.
    pub(crate) width: i64,
    /// How wide and high the frame is that it is in.
    pub(crate) frame: Option<[i64; 2]>,
}

impl Flow {
    pub(crate) fn new(is_main: bool) -> Flow {
        Flow { is_main, width: 0, frame: None }
    }
}

impl<'a> Reader<'a> {
    pub(crate) fn lose(&mut self, what: What, how: How) {
        self.losses.add(what, how, Place::Paragraph(self.paragraph));
    }

    pub(crate) fn damage(&mut self) {
        self.lose(What::Damage, How::Dropped);
    }

    fn document(&mut self) -> Result<(), Error> {
        let parts = self.parts;
        if letters::page(parts.set).is_none() {
            self.losses.add(What::Character, How::Replaced, Place::Document);
        }
        if let Some(info) = info::info(&parts.info) {
            self.document.info = info;
        }
        // The names come first in the stream, and styles need them.
        let mut records = Records::new(&parts.text);
        if let Some(record) = records.clone().find(|record| record.kind == b'!') {
            self.names = Names::of(&record);
        }
        self.styles()?;
        self.numbers(&parts.numberings)?;
        let mut frames = Vec::new();
        let mut texts = Vec::new();
        let mut ends = false;
        for record in records.by_ref() {
            match record.kind {
                b'0' if self.version != Version::Five => {
                    // The numbers of headings.
                    let mut bytes = record.split().map_or(Bytes(&[]), |split| split.rest);
                    let levels =
                        bytes.byte().and_then(|count| Numbering::levels(count, &mut bytes, parts.set));
                    self.headings = levels.map(|levels| Numbering { name: None, levels });
                }
                b'1' | b'4' => self.notes(record.kind, record.body),
                b'd' => self.counts = fields::counts(record.body, self.version),
                b'Y' => self.user_field(record.body),
                b'a' => self.names_of_places(record.body)?,
                b'F' => {
                    self.budget.memory(size_of_val(&record))?;
                    frames.push(record);
                }
                b'N' => texts.push(record),
                b'Z' => {
                    ends = true;
                    break;
                }
                _ => {}
            }
        }
        if !ends {
            self.damage();
        }
        let style = self.page_style("Standard").unwrap_or(0);
        let width = self.pages.get(style).map_or(0, PageStyle::text_width);
        let flow = Flow { width, ..Flow::new(true) };
        let mut free = Vec::new();
        for record in frames {
            for own in Records::new(record.body) {
                match own.kind {
                    b'l' | b'o' => free.extend(self.frame(&own, &flow)?),
                    _ => {}
                }
            }
        }
        // Those on a page come in the order in which somebody reads them.
        let page = |frame: &Frame| if let Anchor::Page(page) = frame.anchor { page } else { 0 };
        free.sort_by_key(|frame| (page(frame), frame.place));
        self.main(&texts, style, free, flow)?;
        Ok(())
    }

    /// The main text.
    fn main(
        &mut self,
        texts: &[crate::bytes::Record<'a>],
        style: usize,
        frames: Vec<Frame>,
        mut flow: Flow,
    ) -> Result<(), Error> {
        let mut section = self.section(style, &NewPage::default(), true)?;
        let mut free = frames.into_iter().peekable();
        // The page that this is at least.
        let mut page = 1;
        for text in texts {
            let mut nodes = Records::new(text.split().map_or(&[][..], |split| split.rest.0));
            while let Some(read) = self.next_node(&mut nodes, &flow)? {
                self.budget.memory((read.blocks.len() + 1) * size_of::<Block>())?;
                let is_first = self.document.sections.is_empty() && section.blocks.is_empty();
                let new = read.page.as_ref().and_then(|new| Some((new, new.style.as_deref()?)));
                if let Some((new, name)) = new {
                    let of = self.page_style(name);
                    if of.is_none() {
                        self.lose(What::Section, How::Dropped);
                    }
                    let of = of.unwrap_or(style);
                    let next = self.section(of, new, is_first)?;
                    let last = std::mem::replace(&mut section, next);
                    if !is_first {
                        self.document.sections.push(last);
                        page += 1;
                    }
                    flow.width = self.pages.get(of).map_or(flow.width, PageStyle::text_width);
                } else if read.has_break {
                    page += 1;
                }
                let is_here = |frame: &Frame| match frame.anchor {
                    Anchor::Page(own) => own <= page,
                    _ => true,
                };
                let mut beside = Vec::new();
                while let Some(frame) = free.next_if(is_here) {
                    beside.extend(self.floating(frame));
                }
                if read.has_break && new.is_none() {
                    section.blocks.extend(read.blocks);
                    section.blocks.append(&mut beside);
                } else {
                    section.blocks.append(&mut beside);
                    section.blocks.extend(read.blocks);
                }
            }
            if nodes.is_broken() {
                self.damage();
            }
        }
        for frame in free {
            let blocks = self.floating(frame);
            section.blocks.extend(blocks);
        }
        if section.blocks.is_empty() {
            section.blocks.push(Block::Paragraph(Paragraph::default()));
        }
        self.document.sections.push(section);
        Ok(())
    }

    /// What is in a frame, to stand between the paragraphs.
    pub(crate) fn floating(&mut self, frame: Frame) -> Vec<Block> {
        if !frame.blocks.is_empty() {
            self.lose(frame.what, How::Approximated);
        }
        frame.blocks
    }

    /// The numberings of StarWriter 5.
    fn numbers(&mut self, data: &[u8]) -> Result<(), Error> {
        self.budget.memory(8 * data.len())?;
        let (all, headings) = lists::numberings(Records::new(data), self.parts.set);
        for own in all {
            if let Some(name) = own.name.clone() {
                self.numberings.insert(name, own);
            }
        }
        self.headings = headings;
        Ok(())
    }

    /// How notes are numbered: those at the foot of a page, and those at the end.
    fn notes(&mut self, kind: u8, body: &[u8]) {
        const AT_THE_END: u8 = b'4';
        let at = if self.version == Version::Five { 2 } else { 8 };
        let own = body.get(at).and_then(|&number| lists::kind(number));
        if kind == AT_THE_END {
            self.document.endnotes.kind = own.unwrap_or(NumberKind::LowerRoman);
        } else {
            self.document.footnotes.kind = own.unwrap_or(NumberKind::Decimal);
        }
    }

    /// What a field of the user shows.
    fn user_field(&mut self, body: &[u8]) {
        const OF_THE_USER: u8 = 1;
        let mut bytes = Bytes(body);
        let own =
            bytes.byte().filter(|&kind| kind == OF_THE_USER).and_then(|_| bytes.word().zip(bytes.words()));
        if let Some((name, words)) = own {
            self.users.insert(name, letters::text(self.parts.set, words));
        }
    }

    /// The names of the bookmarks, which marks in the text mean by their place.
    fn names_of_places(&mut self, body: &[u8]) -> Result<(), Error> {
        self.budget.memory(8 * body.len())?;
        let rest = Records::new(
            body.get(..1)
                .filter(|first| first[0] < b' ')
                .map_or(body, |first| body.get(1 + usize::from(first[0] & 15)..).unwrap_or_default()),
        );
        for record in rest.filter(|own| own.kind == b'B') {
            let mut bytes = Bytes(record.body);
            let name = bytes.word().and_then(|_| bytes.words()).unwrap_or_default();
            self.bookmarks.push(letters::text(self.parts.set, name));
        }
        Ok(())
    }

    /// Takes what a style or a paragraph says, and tells what of it is lost.
    pub(crate) fn look(&mut self, attributes: &[Attribute<'_>], place: Option<u64>) -> Look {
        let mut look = Look::default();
        let place = place.map_or(Place::Document, Place::Paragraph);
        for attribute in attributes {
            match look.take(attribute, With { set: self.parts.set, names: &self.names }) {
                Taken::Yes => {}
                Taken::Lost(what, how) => self.losses.add(what, how, place),
                Taken::Unknown => self.losses.add(What::Unknown, How::Dropped, place),
                Taken::Broken => self.losses.add(What::Damage, How::Dropped, place),
            }
            if attribute.id == id::FONT
                && let Some((font, _)) = attributes::font(attribute, self.parts.set)
                && font.says_more()
                && !self.document.fonts.iter().any(|known| known.name == font.name)
            {
                self.document.fonts.push(font);
            }
        }
        look
    }

    /// Puts the styles in the document.
    fn styles(&mut self) -> Result<(), Error> {
        let parts = self.parts;
        let pool = pool(&parts.styles, &mut self.budget)?;
        if pool.is_broken {
            self.damage();
        }
        let is_known = |own: &&Attribute<'_>| own.id < 0x5000 && own.id != 0;
        let defaults: Vec<_> = pool.defaults.iter().filter(is_known).copied().collect();
        let usual = pool.defaults.iter().find(|own| own.id == id::TABS).and_then(attributes::usual_tab);
        let mut below = self.look(&defaults, None);
        below.chars.font.get_or_insert_with(|| "Times New Roman".into());
        below.chars.size.get_or_insert(Length::points(12));
        below.paras.tabs = None;
        self.document.default_tab = Some(usual.unwrap_or(USUAL_TAB));
        let own_defaults = below.chars.beyond(&CharProps::default(), &self.plain.0);
        self.document.default_chars = own_defaults;
        self.document.default_paras = below.paras.beyond(&ParaProps::default(), &self.plain.1);

        let stored: Vec<Stored<'_>> = pool
            .styles
            .into_iter()
            .filter(|own| matches!(own.family, Stored::CHARACTER | Stored::PARAGRAPH))
            .collect();
        self.budget.memory(stored.len() * 2 * (size_of::<Styled>() + size_of::<Style>()))?;
        for (at, own) in stored.iter().enumerate() {
            let is_character = own.family == Stored::CHARACTER;
            self.by_name[usize::from(is_character)].entry(own.name.clone()).or_insert(at);
        }
        let named = |reader: &Reader<'_>, own: &Stored<'_>, name: &str| {
            reader.by_name[usize::from(own.family == Stored::CHARACTER)].get(name).copied()
        };
        let mut parents = Vec::new();
        for (at, own) in stored.iter().enumerate() {
            let mut look = self.look(&own.attributes, None);
            // A font that is on the way: it says how high its letters are above the line in parts of their size.
            if own.family == Stored::CHARACTER {
                look.paras = ParaProps::default();
            }
            parents.push(named(self, own, &own.parent).filter(|&parent| parent != at));
            self.styles.push(Styled {
                id: StyleId(at as u32),
                own: look,
                look: Look::default(),
                level: own.level,
            });
        }
        // What each comes to with those that it is based on.
        let mut is_done = vec![false; stored.len()];
        for first in 0..stored.len() {
            let mut chain = vec![first];
            while let Some(parent) =
                chain.last().and_then(|&last| parents[last]).filter(|&parent| !is_done[parent])
            {
                self.budget.work(chain.len())?;
                if chain.contains(&parent) {
                    // A circle ends where it closes.
                    if let Some(&last) = chain.last() {
                        parents[last] = None;
                    }
                    break;
                }
                chain.push(parent);
            }
            while let Some(at) = chain.pop() {
                let base = parents[at].map_or(&below, |parent| &self.styles[parent].look);
                self.styles[at].look = raise(self.styles[at].own.over(base));
                is_done[at] = true;
            }
        }
        for (at, own) in stored.iter().enumerate() {
            let is_character = own.family == Stored::CHARACTER;
            let styled = &self.styles[at];
            let base = parents[at].map_or(&below, |parent| &self.styles[parent].look);
            let (chars, mut paras) = if is_character {
                (raise(styled.own.clone()).chars, ParaProps::default())
            } else {
                (
                    styled.look.chars.beyond(&base.chars, &self.plain.0),
                    styled.look.paras_from_edge().beyond(&base.paras_from_edge(), &self.plain.1),
                )
            };
            if let Some(level) = own.level.filter(|_| !is_character) {
                paras.outline_level = Some(level + 1);
            }
            let next = named(self, own, &own.next).filter(|&next| next != at && !is_character);
            self.document.styles.push(Style {
                name: own.name.clone(),
                kind: if is_character { StyleKind::Character } else { StyleKind::Paragraph },
                based_on: parents[at].map(|parent| StyleId(parent as u32)),
                next: next.map(|next| StyleId(next as u32)),
                chars,
                paras,
                ..Style::default()
            });
        }
        Ok(())
    }

    /// The style of paragraphs with this name.
    pub(crate) fn paragraph_style(&self, name: u16) -> Option<usize> {
        self.by_name[0].get(self.names.get(name)?).copied()
    }

    /// The style of characters with this name.
    pub(crate) fn character_style(&self, name: u16) -> Option<usize> {
        self.by_name[1].get(self.names.get(name)?).copied()
    }
}

/// Letters that are higher by a part of their size are so by a length, once the size is known.
pub(crate) fn raise(mut look: Look) -> Look {
    if let (Some(rise), Some(size)) = (look.raised, look.chars.size)
        && look.chars.position == Some(Position::Normal)
    {
        look.chars.position = Some(Position::Raised(size.scaled(rise, 100)));
    }
    look
}

/// What characters look like where nothing is said of them.
fn plain_chars() -> CharProps {
    CharProps {
        bold: Some(false),
        italic: Some(false),
        underline: Some(Underline::None),
        strike: Some(Strike::None),
        outline: Some(false),
        shadow: Some(false),
        capitals: Some(Capitals::None),
        color: Some(Color::Auto),
        background: Some(Color::Auto),
        position: Some(Position::Normal),
        spacing: Some(Length::ZERO),
        ..CharProps::default()
    }
}

/// How a paragraph stands where nothing is said of it.
fn plain_paras() -> ParaProps {
    ParaProps {
        alignment: Some(Alignment::Left),
        left: Some(Length::ZERO),
        right: Some(Length::ZERO),
        first_line: Some(Length::ZERO),
        above: Some(Length::ZERO),
        below: Some(Length::ZERO),
        line_spacing: Some(LineSpacing::default()),
        tabs: Some(Vec::new()),
        keep_together: Some(false),
        keep_with_next: Some(false),
        page_break_before: Some(false),
        outline_level: Some(0),
        borders: Some(Borders::default()),
        background: Some(Color::Auto),
        hyphenation: Some(false),
        ..ParaProps::default()
    }
}
