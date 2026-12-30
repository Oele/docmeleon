//! From a file to a document.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use docmeleon_core::{Budget, Error, How, Length, Limits, Losses, Place, What};
use docmeleon_text::{Block, Counter, Document, ListId, NumberKind, Section, StyleId};

use crate::file::{File, Group};
use crate::frames;
use crate::numbers::Numbers;
use crate::story::Room;
use crate::styles::{DEFAULT_TAB, Letters, Look, Mark, Sheet, UNIT};

/// Reads the document in a file, and says what of it the document does not have.
pub fn read(file: &File<'_>, limits: &Limits) -> Result<(Document, Losses), Error> {
    let mut budget = Budget::new(limits);
    budget.work(file.to_bytes().len())?;
    let mut groups = HashMap::new();
    let mut named: HashMap<&[u8], Group<'_>> = HashMap::new();
    for group in file.groups() {
        budget.memory(4 * size_of::<Group<'_>>())?;
        groups.insert(group.number, group);
        // Of two with the same name one can be empty.
        let known = named.entry(group.name).or_insert(group);
        if known.count == 0 {
            *known = group;
        }
    }
    let group = |name: &[u8]| named.get(name).copied().unwrap_or_default();
    let mut reader = Reader {
        budget,
        losses: Losses::new(),
        document: Document { default_tab: Some(Length::new(DEFAULT_TAB, UNIT)), ..Document::default() },
        sheet: Sheet::new(file, &named),
        misc: group(b"MISC"),
        cells: group(b"BUFMAN"),
        groups,
        fonts: HashMap::new(),
        looks: HashMap::new(),
        named: HashMap::new(),
        numbers: HashMap::new(),
        lists: HashMap::new(),
        counter: Counter::new(),
        page_numbers: None,
        shown: HashSet::new(),
        told: HashSet::new(),
        left_edge: Length::ZERO,
        right_edge: Length::ZERO,
        paper_width: Length::ZERO,
        place: 0,
    };
    let (pages, is_whole) = frames::pages(named.get(&b"PAGES"[..]), &mut reader.budget)?;
    if !is_whole || pages.is_empty() {
        reader.lose(What::Damage, How::Dropped);
    }
    if pages.is_empty() {
        reader.only_text()?;
    } else {
        let parts = reader.pages(&pages)?;
        reader.sections(parts)?;
    }
    Ok((reader.document, reader.losses))
}

pub(crate) struct Reader<'a> {
    pub(crate) budget: Budget,
    pub(crate) losses: Losses,
    pub(crate) document: Document,
    pub(crate) sheet: Sheet<'a>,
    /// The groups with the number styles and with the places of cells, and all by their numbers.
    pub(crate) misc: Group<'a>,
    pub(crate) cells: Group<'a>,
    pub(crate) groups: HashMap<u16, Group<'a>>,
    /// The fonts and the styles that are read already, by their numbers.
    pub(crate) fonts: HashMap<u8, Option<Letters>>,
    pub(crate) looks: HashMap<u16, Arc<Look>>,
    pub(crate) named: HashMap<u16, StyleId>,
    pub(crate) numbers: HashMap<u16, Option<Arc<Numbers>>>,
    pub(crate) lists: HashMap<Mark, ListId>,
    pub(crate) counter: Counter,
    /// What the numbers of pages look like that the page being read has first.
    pub(crate) page_numbers: Option<NumberKind>,
    /// The frames and the texts that the document has already.
    pub(crate) shown: HashSet<(u16, u16)>,
    pub(crate) told: HashSet<u16>,
    /// The margins of the page that is read now, and how wide it is.
    pub(crate) left_edge: Length,
    pub(crate) right_edge: Length,
    pub(crate) paper_width: Length,
    /// Where in the file the text is that is read now.
    place: usize,
}

impl Reader<'_> {
    pub(crate) fn lose(&mut self, what: What, how: How) {
        self.losses.add(what, how, Place::Byte(self.place as u64));
    }

    /// The text in the group with this number.
    pub(crate) fn text_of(&mut self, number: u16) -> Result<Vec<u8>, Error> {
        let Some(group) = self.groups.get(&number).copied() else {
            self.lose(What::Damage, How::Dropped);
            return Ok(Vec::new());
        };
        self.place = group.place;
        let (text, is_whole) = group.text(&mut self.budget)?;
        if !is_whole {
            self.lose(What::Damage, How::Dropped);
        }
        Ok(text)
    }

    /// The texts of a file whose pages cannot be read, one after the other.
    fn only_text(&mut self) -> Result<(), Error> {
        let is_text = |group: &&Group<'_>| group.name.starts_with(b"WORK") && group.kind & 0x0f == 1;
        let mut texts: Vec<u16> = self.groups.values().filter(is_text).map(|group| group.number).collect();
        texts.sort_unstable();
        let mut section = Section::default();
        for number in texts {
            let text = self.text_of(number)?;
            let pieces = self.story(&text, Room::default())?;
            section.blocks.extend(pieces.into_iter().map(|piece| Block::Paragraph(piece.paragraph)));
        }
        self.document.sections.push(section);
        Ok(())
    }
}
