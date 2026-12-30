//! From a file of Papyrus to a document.

use std::collections::{HashMap, HashSet};
use std::ops::Range;
use std::sync::Arc;

use docmeleon_core::{Budget, Error, How, Length, Limits, Losses, Place, What};
use docmeleon_text::{
    Block, Break, CharProps, Document, Inline, InlineKind, Note, NoteId, NoteKind, NumbersAgain, ParaProps,
    Paragraph, Section, StyleId,
};

use crate::file::{self, Blocks, File, UNICODE};
use crate::looks::{Letters, Looks, Shape, State, paras};
use crate::objects::{Kind, Objects};
use crate::pages::{Pages, Sheet, paper};
use crate::pictures::Pictures;
use crate::styles::Styles;
use crate::text::Placed;
use crate::tokens::{Token, Tokens, code};

/// Tab stops are so far apart behind those that a paragraph has. We do not know what the program does.
const DEFAULT_TAB: Length = Length::points(36);

/// Reads the document in a file, and says what of it the document does not have.
pub fn read(file: &File<'_>, limits: &Limits) -> Result<(Document, Losses), Error> {
    let mut budget = Budget::new(limits);
    budget.work(2 * file.len())?;
    let blocks = file.blocks()?;
    let mut losses = Losses::new();
    if let Some(place) = blocks.damage() {
        losses.add(What::Damage, How::Dropped, Place::Byte(place as u64));
    }
    let text = blocks.get(b"OBJC").unwrap_or_else(|| {
        losses.add(What::Damage, How::Dropped, Place::Document);
        file::Block { place: file.len(), data: &[] }
    });
    let mut objects = Objects::of(&blocks, text, &mut budget)?;
    if let Some(place) = objects.damage {
        losses.add(What::Damage, How::Dropped, Place::Byte(place as u64));
    }
    let pages = Pages::of(&blocks, &mut budget)?;
    pages.number(&mut objects);

    let is_old = blocks.version < UNICODE;
    let mut looks = Looks::of(&blocks, &mut budget)?;
    let styles = Styles::of(&blocks, &mut looks, &mut budget)?;
    let survey = Survey::of(&objects, is_old, &mut budget)?;
    let usual = (
        (*looks.letters(&survey.usual, &mut budget)?).clone(),
        paras(&Shape::default(), is_old, &mut budget)?,
    );
    let document = Document {
        default_chars: usual.0.clone(),
        default_paras: usual.1.clone(),
        default_tab: Some(DEFAULT_TAB),
        fonts: looks.known_fonts(),
        ..Document::default()
    };
    let pictures = Pictures::of(&blocks, &mut budget)?;
    let mut ids = HashMap::new();
    for (index, object) in objects.all.iter().enumerate() {
        budget.memory(16)?;
        ids.entry(object.id).or_insert(index);
    }
    let mut reader = Reader {
        blocks: &blocks,
        objects: &objects,
        pages: &pages,
        document,
        budget,
        losses,
        looks,
        styles,
        usual,
        pictures,
        is_shown: vec![false; objects.all.len()],
        ids,
        anchored: survey.anchored,
        depth: 0,
        known: HashMap::new(),
        bookmarks: HashSet::new(),
        notes: HashMap::new(),
        numbers: Vec::new(),
        masters: HashMap::new(),
        evens: Vec::new(),
    };
    reader.all()?;
    Ok((reader.document, reader.losses))
}

/// What has to be known of all lines before the first paragraph is made.
struct Survey {
    /// How most letters look.
    usual: Letters,
    /// The objects that have a place in some text.
    anchored: HashSet<u32>,
}

impl Survey {
    fn of(objects: &Objects<'_>, is_old: bool, budget: &mut Budget) -> Result<Survey, Error> {
        let mut counts: HashMap<Letters, usize> = HashMap::new();
        let mut anchored = HashSet::new();
        let mut state = State::default();
        for object in &objects.all {
            if !object.goes_on {
                state = State::default();
            }
            for line in &objects.lines[object.lines.clone()] {
                budget.work(line.tokens.len())?;
                let mut letters = 0;
                for token in Tokens::new(line.tokens, is_old) {
                    match token {
                        Token::Letter(_) => letters += 1,
                        Token::Bytes(code::ANCHOR, data) => {
                            budget.memory(8)?;
                            anchored.insert(objects.order.long(data, 0));
                        }
                        Token::Set(..) => {
                            let last = state.letters;
                            state.take(token);
                            if state.letters.plain() != last.plain() && letters > 0 {
                                budget.memory(size_of::<Letters>())?;
                                *counts.entry(last.plain()).or_default() += std::mem::take(&mut letters);
                            }
                        }
                        _ => {}
                    }
                }
                *counts.entry(state.letters.plain()).or_default() += letters;
            }
        }
        let usual = counts.into_iter().max_by_key(|(letters, count)| (*count, letters.order()));
        Ok(Survey { usual: usual.map(|(letters, _)| letters).unwrap_or_default(), anchored })
    }
}

pub(crate) struct Reader<'a> {
    pub(crate) blocks: &'a Blocks<'a>,
    pub(crate) objects: &'a Objects<'a>,
    pages: &'a Pages,
    pub(crate) document: Document,
    pub(crate) budget: Budget,
    losses: Losses,
    pub(crate) looks: Looks,
    pub(crate) styles: Styles,
    /// How letters and paragraphs look where nothing else is said.
    pub(crate) usual: (CharProps, ParaProps),
    pub(crate) pictures: Pictures<'a>,
    /// Which objects are in the document already.
    pub(crate) is_shown: Vec<bool>,
    pub(crate) ids: HashMap<u32, usize>,
    anchored: HashSet<u32>,
    /// How many texts there are within each other.
    pub(crate) depth: usize,
    /// How letters look, by what is said of them and the style of their paragraph.
    pub(crate) known: HashMap<(Letters, u32), (CharProps, Option<StyleId>)>,
    pub(crate) bookmarks: HashSet<Arc<str>>,
    /// The notes that nothing in the text has shown yet, by their ids.
    pub(crate) notes: HashMap<u32, NoteId>,
    /// The page of each note, and its number.
    pub(crate) numbers: Vec<(usize, u32)>,
    masters: HashMap<usize, Master>,
    /// Of each section: whether its even pages have a master page of their own, and how much memory a copy of what is on the other takes.
    evens: Vec<(bool, usize)>,
}

/// What a master page has.
struct Master {
    header: Vec<Block>,
    footer: Vec<Block>,
    sheet: Sheet,
    /// How much memory both of the first take.
    size: usize,
}

/// A part of the text whose pages have the same master pages.
struct Part {
    /// The master pages of its pages with an even number, and of those with an odd one.
    masters: [usize; 2],
    /// The same of its first page, if that has others.
    first: Option<[usize; 2]>,
    /// Its pages, the last one too.
    pages: [usize; 2],
    blocks: Vec<Block>,
}

impl Reader<'_> {
    pub(crate) fn lose(&mut self, what: What, how: How, place: usize) {
        self.losses.add(what, how, Place::Byte(place as u64));
    }

    /// The objects of a kind on the pages of the text.
    fn frames(&self, kind: Kind) -> Vec<usize> {
        let of = |(index, object): (usize, &crate::objects::Object<'_>)| {
            (object.kind == kind && object.page > self.pages.masters).then_some(index)
        };
        self.objects.all.iter().enumerate().filter_map(of).collect()
    }

    fn all(&mut self) -> Result<(), Error> {
        self.gather_notes()?;
        let body = self.text(&self.frames(Kind::Body))?;
        let body = self.with_objects(body)?;
        self.sections(body)?;
        // Notes that are of no text: nothing shows them.
        if !self.notes.is_empty() {
            self.losses.add(What::Note, How::Dropped, Place::Document);
        }
        self.settle_numbers();
        for index in 0..self.objects.all.len() {
            let object = &self.objects.all[index];
            let has_own = matches!(object.kind, Kind::Template | Kind::Notes | Kind::Body);
            // Nobody sees what is on a master page that no page has. What is on page 0 is beside the paper.
            let is_hidden =
                (1..=self.pages.masters).contains(&object.page) && !self.masters.contains_key(&object.page);
            if !self.is_shown[index] && !has_own && !is_hidden {
                let is_empty =
                    object.lines.is_empty() && object.kind != Kind::Picture && object.kind != Kind::Drawing;
                let what = if object.kind == Kind::Cell { What::Table } else { What::Object };
                if !is_empty {
                    self.lose(what, How::Dropped, object.place);
                }
            }
        }
        let (chars, paras) = &self.usual;
        self.document.styles = std::mem::take(&mut self.styles).finish(chars, paras);
        Ok(())
    }

    /// Reads the text of all footnotes, which is in frames of its own.
    fn gather_notes(&mut self) -> Result<(), Error> {
        let mut last = None;
        for placed in self.text(&self.frames(Kind::Notes))? {
            let Some(id) = placed.note else {
                // Text before the first note.
                self.losses.add(What::Note, How::Dropped, Place::Document);
                continue;
            };
            if last != Some(id) {
                let kind = NoteKind::Footnote;
                self.budget.memory(size_of::<Note>())?;
                self.notes.insert(id, NoteId(self.document.notes.len() as u32));
                self.document.notes.push(Note { kind, mark: None, blocks: Vec::new() });
                last = Some(id);
            }
            if let Some(note) = self.document.notes.last_mut() {
                note.blocks.push(placed.block);
            }
        }
        Ok(())
    }

    /// Notes may have numbers from another one on, and again on each page.
    fn settle_numbers(&mut self) {
        let Some(&(_, start)) = self.numbers.first() else { return };
        self.document.footnotes.start = start.clamp(1, 0x4000);
        let again = self.numbers.windows(2).any(|pair| pair[1].1 <= pair[0].1 && pair[1].0 > pair[0].0);
        if again {
            self.document.footnotes.again = NumbersAgain::Page;
        }
    }

    /// Puts what stands on the pages behind the last paragraph that begins there, or before.
    fn with_objects(&mut self, body: Vec<Placed>) -> Result<Vec<Placed>, Error> {
        let mut behind: Vec<(usize, usize, Vec<Block>)> = Vec::new();
        // Those with a place in some text come with it. If nobody has come upon that place, they are as the others: a frame may have its
        // own place in it.
        for is_anchored in [false, true] {
            for index in 0..self.objects.all.len() {
                let object = &self.objects.all[index];
                if self.is_shown[index]
                    || object.page <= self.pages.masters
                    || self.anchored.contains(&object.id) != is_anchored
                {
                    continue;
                }
                let blocks = self.object(index)?;
                if !blocks.is_empty() {
                    let at = body.partition_point(|placed| placed.start <= object.page);
                    behind.push((at, object.page, blocks));
                }
            }
        }
        behind.sort_by_key(|(at, page, _)| (*at, *page));
        let mut all = Vec::with_capacity(body.len() + behind.len());
        let mut behind = behind.into_iter().peekable();
        let mut body = body.into_iter();
        for at in 0..=body.len() {
            while let Some((_, page, blocks)) = behind.next_if(|(place, ..)| *place == at) {
                // They are on the page that the paragraph before them ends on, or on one of their own.
                let page = all.last().map_or(page, |last: &Placed| last.end.max(page.min(last.end)));
                let then = all.last_mut().and_then(|last: &mut Placed| last.then.take());
                all.extend(blocks.into_iter().map(|block| Placed {
                    block,
                    start: page,
                    end: page,
                    then: None,
                    note: None,
                }));
                if let Some(last) = all.last_mut() {
                    last.then = then;
                }
            }
            all.extend(body.next());
        }
        Ok(all)
    }

    /// Makes sections of the text: a new one where the pages have other master pages.
    fn sections(&mut self, body: Vec<Placed>) -> Result<(), Error> {
        let start = body.first().map_or(self.pages.masters + 1, |placed| placed.start);
        let new = |pages: &Pages, page: usize| Part {
            masters: pages.masters_of(page),
            first: None,
            pages: [page; 2],
            blocks: Vec::new(),
        };
        let mut part = new(self.pages, start);
        let mut then = None;
        for Placed { mut block, start, end, then: next, .. } in body {
            let is_new_page = start > part.pages[1] || then == Some(Break::Page) && start >= part.pages[1];
            if is_new_page && self.pages.masters_of(start) != part.masters && !part.blocks.is_empty() {
                self.section(std::mem::replace(&mut part, new(self.pages, start)))?;
                then = None;
            }
            for page in part.pages[1] + 1..=end {
                let masters = self.pages.masters_of(page);
                if masters == part.masters {
                    continue;
                }
                // The text goes on over the end of the first page, and all others are different: that a document can say.
                if part.first.is_none() && page == part.pages[0] + 1 {
                    part.first = Some(std::mem::replace(&mut part.masters, masters));
                } else {
                    self.losses.add(What::Section, How::Approximated, Place::Document);
                    break;
                }
            }
            part.pages[1] = part.pages[1].max(end);
            if let Some(then) = then.take() {
                self.budget.memory(size_of::<Inline>())?;
                put_break(&mut block, then);
            }
            then = next;
            part.blocks.push(block);
        }
        self.section(part)?;
        self.settle_sections()
    }

    fn section(&mut self, part: Part) -> Result<(), Error> {
        let shown = self.pages.shown(part.pages[0]);
        let of_first = |masters: [usize; 2]| masters[shown.rem_euclid(2) as usize];
        let [mut even, odd] = part.masters;
        // One page has only one of the two.
        let is_one = part.pages[0] == part.pages[1];
        let main = if is_one { of_first(part.masters) } else { odd };
        if is_one {
            even = main;
        }
        let first = part.first.map(of_first);
        let page = part.pages[0];
        let mut section = Section { blocks: part.blocks, ..Section::default() };
        self.budget.memory(size_of::<Section>())?;
        let Master { sheet, size, .. } = self.master(main, page)?;
        let (sheet, size) = (sheet.clone(), *size);
        self.evens.push((even != main, size));
        (section.page, section.columns) = (sheet.page, sheet.columns.clone());
        for (master, which) in [(Some(main), 0), (Some(even).filter(|&even| even != main), 1), (first, 2)] {
            let Some(number) = master else { continue };
            let master = self.master(number, page)?;
            let size = master.size;
            let (header, footer) = (master.header.clone(), master.footer.clone());
            let other = master.sheet.clone();
            self.budget.memory(size)?;
            for (bands, blocks) in [(&mut section.headers, header), (&mut section.footers, footer)] {
                let band = match which {
                    0 => &mut bands.other,
                    1 => &mut bands.even,
                    _ => &mut bands.first,
                };
                *band = Some(blocks).filter(|blocks| !blocks.is_empty());
            }
            let is_same = other.columns == sheet.columns && other.page.margins == sheet.page.margins;
            match which {
                1 if other.is_mirror_of(&sheet) => self.document.mirrored_margins = true,
                2 => section.first_page_differs = true,
                _ => {}
            }
            if !is_same && !(which == 1 && other.is_mirror_of(&sheet)) {
                self.losses.add(What::Section, How::Approximated, Place::Document);
            }
        }
        if even != main {
            self.document.even_pages_differ = true;
        }
        let is_first = self.document.sections.is_empty();
        let number = u32::try_from(shown).unwrap_or(0);
        section.first_page = Some(number).filter(|&number| is_first && number > 1);
        if section.blocks.is_empty() {
            section.blocks.push(Block::Paragraph(Paragraph::default()));
        }
        self.document.sections.push(section);
        Ok(())
    }

    /// Whether even pages differ holds for the whole of a document: a part that has the same on all pages has it twice then.
    fn settle_sections(&mut self) -> Result<(), Error> {
        if !self.document.even_pages_differ {
            return Ok(());
        }
        for (section, (_, size)) in
            self.document.sections.iter_mut().zip(&self.evens).filter(|(_, (has, _))| !has)
        {
            self.budget.memory(*size)?;
            section.headers.even = section.headers.other.clone();
            section.footers.even = section.footers.other.clone();
        }
        Ok(())
    }

    /// What a master page has, and how the text stands on its pages, of which one is given.
    fn master(&mut self, number: usize, page: usize) -> Result<&Master, Error> {
        if !self.masters.contains_key(&number) {
            let left = self.budget.memory_left();
            let paper = paper(self.blocks);
            let on = |page: usize, kind: Kind| {
                self.objects.all.iter().filter(move |object| object.page == page && object.kind == kind)
            };
            let mut frames: Vec<_> = on(number, Kind::Template).collect();
            if frames.is_empty() {
                frames.extend(on(page, Kind::Body));
            }
            let mut sheet = Sheet::of(paper, &frames);
            let all: Range<usize> = 0..self.objects.all.len();
            let mut shown: Vec<usize> = all
                .filter(|&index| {
                    let object = &self.objects.all[index];
                    object.page == number && !self.is_shown[index] && !self.anchored.contains(&object.id)
                })
                .collect();
            shown.sort_by_key(|&index| (self.objects.all[index].top, self.objects.all[index].left));
            let (mut header, mut footer) = (Vec::new(), Vec::new());
            for index in shown {
                let object = &self.objects.all[index];
                let is_above = match object.kind {
                    Kind::Header => true,
                    Kind::Footer => false,
                    _ => (object.top + object.bottom).scaled(1, 2) < sheet.page.height.scaled(1, 2),
                };
                let blocks = match object.kind {
                    Kind::Header | Kind::Footer => self.within(index)?,
                    _ => self.object(index)?,
                };
                if blocks.iter().all(|block| crate::frames::is_blank(std::slice::from_ref(block))) {
                    continue;
                }
                if is_above {
                    if header.is_empty() {
                        sheet.page.header = object.top.max(Length::ZERO);
                    }
                    header.extend(blocks);
                } else {
                    sheet.page.footer = (sheet.page.height - object.bottom).max(Length::ZERO);
                    footer.extend(blocks);
                }
            }
            let size = left - self.budget.memory_left();
            self.masters.insert(number, Master { header, footer, sheet, size });
        }
        Ok(&self.masters[&number])
    }
}

/// Lets a block begin on a new page or in a new column. A table does that if its first paragraph does.
fn put_break(block: &mut Block, then: Break) {
    match block {
        Block::Paragraph(paragraph) => match then {
            Break::Page => paragraph.props.page_break_before = Some(true),
            Break::Column => paragraph.inlines.insert(0, Inline::new(InlineKind::Break(then))),
        },
        Block::Table(table) => {
            let cell = table.rows.first_mut().and_then(|row| row.cells.first_mut());
            if let Some(block) = cell.and_then(|cell| cell.blocks.first_mut()) {
                put_break(block, then);
            }
        }
    }
}
