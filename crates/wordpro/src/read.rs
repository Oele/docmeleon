//! From a file to a document.
//!
//! A file is a document with others in it, each in a place that has a next one: what the program shows as tabs at the edge of its
//! window. Each has a division, which names the layout of its pages, and in that stands its text.

use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::sync::Arc;

use docmeleon_core::{Budget, Error, How, Length, Limits, Losses, Place, What};
use docmeleon_text::{
    Block, Break, CharProps, Counter, Document, Item, Label, LabelEnd, ParaProps, Paragraph, Section,
    SectionStart, Style, StyleId, StyleKind, TabStop,
};

use crate::file::{File, Parts};
use crate::frames::Stored;
use crate::layouts::Layouts;
use crate::letters::{Fonts, words};
use crate::lists::Known;
use crate::objects::{Id, Objects, tag};
use crate::pages::{Numbers, Open, printer};
use crate::paragraphs::{self, Raw, Turn, kind};
use crate::props::tab_stops;
use crate::styles::{self, Styled};

/// How far tab stops are apart after those that are said.
const USUAL_TAB: Length = Length::points(36);

/// Reads the document in a file, and says what of it the document does not have.
pub fn read(file: &File<'_>, limits: &Limits) -> Result<(Document, Losses), Error> {
    let mut budget = Budget::new(limits);
    let parts = file.parts(&mut budget)?;
    let layouts = Layouts::read(&parts.objects, &mut budget)?;
    let mut reader = Reader {
        parts: &parts,
        layouts: &layouts,
        objects: &parts.objects,
        plain: (styles::plain_chars(), styles::plain_paras()),
        fonts: Rc::default(),
        all_fonts: HashMap::new(),
        styles: Vec::new(),
        known_styles: HashMap::new(),
        known_character_styles: HashMap::new(),
        lists: HashMap::new(),
        pictures: HashMap::new(),
        stories: Vec::new(),
        printer: None,
        is_mirrored: false,
        differs: false,
        counter: Counter::new(),
        document: Document::default(),
        losses: Losses::new(),
        budget,
        paragraph: 0,
    };
    reader.document()?;
    Ok((reader.document, reader.losses))
}

pub(crate) struct Reader<'a> {
    pub(crate) parts: &'a Parts<'a>,
    pub(crate) objects: &'a Objects<'a>,
    pub(crate) layouts: &'a Layouts<'a>,
    /// What is so where nothing is said.
    plain: (CharProps, ParaProps),
    /// The fonts of the document that is read, and those of all.
    pub(crate) fonts: Rc<Fonts>,
    all_fonts: HashMap<Id, Rc<Fonts>>,
    pub(crate) styles: Vec<Styled<'a>>,
    /// The styles of paragraphs that were met, by where they are in the list above.
    known_styles: HashMap<Id, Option<usize>>,
    known_character_styles: HashMap<Id, Option<StyleId>>,
    pub(crate) lists: HashMap<Id, Option<Known>>,
    pub(crate) pictures: HashMap<Id, Option<Stored>>,
    /// The texts that are read, each in the one before.
    stories: Vec<Id>,
    /// The paper of the printer.
    pub(crate) printer: Option<[Length; 2]>,
    /// Of some pages the left ones have the margins of the right ones the other way round, and of some they do not.
    pub(crate) is_mirrored: bool,
    pub(crate) differs: bool,
    counter: Counter,
    pub(crate) document: Document,
    pub(crate) losses: Losses,
    pub(crate) budget: Budget,
    paragraph: u64,
}

/// A division of a document.
struct Division<'a> {
    flags: u16,
    /// Another file that it is.
    file: &'a [u8],
    page: Option<Id>,
}

/// Which text is read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Of {
    /// The main text.
    Main,
    /// One in a frame or a cell.
    Inner,
    Band,
}

/// What holds for a whole text.
#[derive(Clone, Debug)]
pub(crate) struct Flow {
    pub(crate) of: Of,
    /// How wide it is.
    pub(crate) width: Length,
    /// How much further in its left and right edges are than those of the page's text.
    pub(crate) shift: [Length; 2],
    /// The numbers of pages in it.
    pub(crate) numbers: Numbers,
    /// The numbers of pages in it are not shown on this page.
    pub(crate) hides_numbers: bool,
    /// The next paragraph starts a page or a column.
    pub(crate) start: Option<Break>,
}

impl Flow {
    pub(crate) fn new(of: Of, width: Length) -> Flow {
        Flow {
            of,
            width,
            shift: [Length::ZERO; 2],
            numbers: Numbers::default(),
            hides_numbers: false,
            start: None,
        }
    }

    /// For a text in a frame or a cell of this one.
    pub(crate) fn inner(&self, width: Length) -> Flow {
        let of = if self.of == Of::Main { Of::Inner } else { self.of };
        Flow { numbers: self.numbers, hides_numbers: self.hides_numbers, ..Flow::new(of, width) }
    }
}

/// A text.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Story {
    pub(crate) first: Option<Id>,
}

impl<'a> Reader<'a> {
    pub(crate) fn lose(&mut self, what: What, how: How) {
        self.losses.add(what, how, Place::Paragraph(self.paragraph));
    }

    pub(crate) fn damage(&mut self) {
        self.lose(What::Damage, How::Dropped);
    }

    fn document(&mut self) -> Result<(), Error> {
        if !self.parts.is_whole {
            self.losses.add(What::Damage, How::Dropped, Place::Document);
        }
        self.budget.work(self.objects.len())?;
        self.document.default_chars = CharProps {
            font: Some(Arc::from("Times New Roman")),
            size: Some(Length::points(12)),
            ..CharProps::default()
        };
        self.document.default_tab = Some(USUAL_TAB);
        self.information();
        let documents = self.documents()?;
        self.look_ahead(&documents)?;
        for &(id, ref divisions) in &documents {
            self.fonts = self.fonts_of(id)?;
            for &division in divisions {
                self.division(division)?;
            }
        }
        if self.document.sections.is_empty() && !self.parts.is_whole {
            self.loose_texts()?;
        }
        if self.document.sections.is_empty() {
            // With a part missing nobody can say whether it had any.
            return Err(if self.parts.is_whole { Error::NoText } else { Error::NotThisFormat });
        }
        self.document.mirrored_margins = self.is_mirrored && !self.differs;
        if self.is_mirrored && self.differs {
            self.losses.add(What::Section, How::Approximated, Place::Document);
        }
        self.other_styles()
    }

    /// The documents in the file with their divisions, each document before those in it.
    fn documents(&mut self) -> Result<Vec<(Id, Vec<Id>)>, Error> {
        let mut divisions: HashMap<Id, Vec<InRow>> = HashMap::new();
        for (id, mut numbers) in self.objects.all(tag::DIVISION) {
            self.budget.memory(3 * size_of::<Id>() + 32)?;
            let Some(node) = numbers.node() else { continue };
            let Some(outer) = node.outer else { continue };
            divisions.entry(outer).or_default().push((id, node.previous, node.next));
        }
        // Where a document stands says its place: that names the document that it is in, the one after it and the first of those in it.
        let place = |id: Id| {
            let mut numbers = self.objects.get(Some(id), tag::DOCUMENT)?;
            numbers.node()?;
            if numbers.is_early() {
                numbers.u16()?;
            }
            if !numbers.is_new() || numbers.u8()? != 0 {
                numbers.id()?;
            }
            numbers.u16()?;
            self.objects.get(numbers.id()?, tag::SOCKET)?.node()
        };
        let all: Vec<Id> = self.objects.all(tag::DOCUMENT).map(|(id, _)| id).collect();
        self.budget.memory(all.len() * 64)?;
        let is_outer = |id: &Id| place(*id).is_none_or(|place| place.outer.is_none());
        // Those that are in none come first, and then also those that none of these leads to.
        let mut left: Vec<Id> = all.iter().rev().copied().filter(|id| !is_outer(id)).collect();
        left.extend(all.iter().rev().filter(|id| is_outer(id)));
        let mut out = Vec::new();
        let mut seen = HashSet::new();
        while let Some(id) = left.pop() {
            if !self.objects.has(id, tag::DOCUMENT) || !seen.insert(id) {
                continue;
            }
            out.push((id, divisions.get(&id).map(|own| in_order(own)).unwrap_or_default()));
            // The first of those in it is read before the next one beside it.
            if let Some(place) = place(id) {
                left.extend(place.next);
                left.extend(place.inner);
            }
        }
        Ok(out)
    }

    /// What has to be known of all before the first is read: the paper of the printer, and whether left pages have headers and
    /// footers of their own.
    fn look_ahead(&mut self, documents: &[(Id, Vec<Id>)]) -> Result<(), Error> {
        for (_, mut numbers) in self.objects.all(tag::DOCUMENT) {
            self.budget.work(numbers.rest().len())?;
            if numbers.node().is_some_and(|node| node.outer.is_none()) && self.printer.is_none() {
                self.printer = printer(numbers.rest());
            }
        }
        let divisions = documents.iter().flat_map(|(_, divisions)| divisions);
        let mut pages: Vec<_> = divisions.filter_map(|&id| self.division_of(id)?.page).collect();
        let sections = self.objects.all(tag::SECTION).filter_map(|(id, _)| self.section_of(id)?.1);
        pages.extend(sections);
        self.budget.memory(pages.len() * size_of::<Id>())?;
        pages.sort_unstable();
        pages.dedup();
        for page in pages {
            if self.has_left_bands(page)? {
                self.document.even_pages_differ = true;
                break;
            }
        }
        Ok(())
    }

    /// Whether there is anything in a text.
    pub(crate) fn says_anything(&mut self, id: Option<Id>) -> Result<bool, Error> {
        let mut next = self.story(id).and_then(|story| story.first);
        for _ in 0..self.objects.len() {
            let Some(raw) = next.and_then(|id| paragraphs::raw(self.objects, id)) else { break };
            self.budget.work(1 + raw.runs.len())?;
            if raw.runs.iter().any(|run| !matches!(run.kind, kind::END | kind::MARK)) {
                return Ok(true);
            }
            next = raw.next;
        }
        Ok(false)
    }

    fn fonts_of(&mut self, document: Id) -> Result<Rc<Fonts>, Error> {
        if let Some(known) = self.all_fonts.get(&document) {
            return Ok(known.clone());
        }
        let fonts = match self.objects.get(Some(document), tag::DOCUMENT) {
            Some(numbers) => {
                self.budget.work(numbers.rest().len())?;
                Rc::new(Fonts::find(numbers, &mut self.budget)?)
            }
            None => Rc::default(),
        };
        self.all_fonts.insert(document, fonts.clone());
        Ok(fonts)
    }

    /// The texts of a file of which the end is missing, and with it all that says which of them comes where.
    fn loose_texts(&mut self) -> Result<(), Error> {
        let documents: Vec<Id> = self.objects.all(tag::DOCUMENT).map(|(id, _)| id).collect();
        for id in documents {
            self.fonts = self.fonts_of(id)?;
            if !self.fonts.is_empty() {
                break;
            }
        }
        let mut section = Section::default();
        let width = self.width(&section);
        let mut seen = HashSet::new();
        let all: Vec<Id> = self.objects.all(tag::PARAGRAPH).map(|(id, _)| id).collect();
        self.budget.memory(all.len() * size_of::<Id>())?;
        for id in all {
            let Some(raw) = paragraphs::raw(self.objects, id) else { continue };
            self.budget.work(1 + raw.runs.len())?;
            if raw.previous.is_some_and(|id| self.objects.has(id, tag::PARAGRAPH)) {
                continue;
            }
            let mut blocks = Vec::new();
            self.paragraphs(Some(id), &mut seen, &mut Flow::new(Of::Inner, width), &mut blocks)?;
            if !is_blank(&blocks) {
                section.blocks.append(&mut blocks);
            }
        }
        if !section.blocks.is_empty() {
            self.document.sections.push(section);
        }
        Ok(())
    }

    /// What a division says.
    fn division_of(&self, id: Id) -> Option<Division<'a>> {
        let mut numbers = self.objects.get(Some(id), tag::DIVISION)?;
        numbers.node()?;
        if numbers.is_early() {
            numbers.u16()?;
        }
        numbers.id()?;
        let flags = numbers.u16()?;
        let file = numbers.words()?;
        numbers.words()?;
        numbers.words()?;
        Some(Division { flags, file, page: numbers.id()? })
    }

    /// Whether a stretch of text begins on the page of the one before, and its page.
    fn section_of(&self, id: Id) -> Option<(bool, Option<Id>)> {
        let mut numbers = self.objects.get(Some(id), tag::SECTION)?;
        numbers.node()?;
        numbers.id()?;
        numbers.id()?;
        numbers.u16()?;
        Some((numbers.u16()? != 0, numbers.id()?))
    }

    fn division(&mut self, id: Id) -> Result<(), Error> {
        const HAS_TEXT: u16 = 1;
        let Some(Division { flags, file, page }) = self.division_of(id) else {
            self.damage();
            return Ok(());
        };
        if flags & HAS_TEXT == 0 {
            // A script.
            self.lose(What::Own, How::Dropped);
            return Ok(());
        }
        if !file.is_empty() {
            self.lose(What::Object, How::Dropped);
            return Ok(());
        }
        // One without pages only holds the others.
        page.map_or(Ok(()), |page| self.main(page))
    }

    /// The text of a division, with the layout of its pages.
    fn main(&mut self, page: Id) -> Result<(), Error> {
        let mut page = page;
        let (mut open, content) = self.section(page, true)?;
        let mut flow = Flow::new(Of::Main, self.width(&open.section));
        let mut next = self.story(content).and_then(|story| story.first);
        if self.enter(content)?.is_none() {
            self.damage();
            return self.close(open);
        }
        let mut seen = HashSet::new();
        while let Some(id) = next {
            let Some(raw) = self.next_paragraph(id, &mut seen)? else { break };
            next = raw.next;
            let mut read = self.paragraph(&raw, &mut flow)?;
            self.budget.memory(read.blocks.len() * size_of::<Block>())?;
            if let Some(turn) = read.before {
                self.turn(turn, &mut page, &mut open, &mut flow)?;
            }
            open.section.blocks.append(&mut read.blocks);
            if let Some(turn) = read.after {
                self.turn(turn, &mut page, &mut open, &mut flow)?;
            }
        }
        self.stories.pop();
        self.close(open)
    }

    fn turn(&mut self, turn: Turn, page: &mut Id, open: &mut Open, flow: &mut Flow) -> Result<(), Error> {
        match turn {
            Turn::Break(at) => flow.start = Some(at),
            Turn::Page(id) => {
                *page = id;
                let new = self.section(id, false)?.0;
                self.change(open, new, flow)?;
            }
            Turn::Section(id) => self.stretch(id, page, open, flow)?,
        }
        Ok(())
    }

    /// Goes on in another section.
    fn change(&mut self, open: &mut Open, mut new: Open, flow: &mut Flow) -> Result<(), Error> {
        flow.width = self.width(&new.section);
        flow.start = None;
        if open.section.blocks.is_empty() {
            // Nothing stood in it yet: this one begins as that one did.
            let old = &mut open.section;
            if new.section.start == SectionStart::Continuous {
                old.columns = new.section.columns;
            } else {
                new.section.first_page = new.section.first_page.or(old.first_page);
                *open = new;
            }
            return Ok(());
        }
        let old = std::mem::replace(open, new);
        self.close(old)
    }

    /// Ends a section.
    fn close(&mut self, open: Open) -> Result<(), Error> {
        let Open { mut section, before, after } = open;
        self.budget.memory((before.len() + after.len()) * size_of::<Block>())?;
        section.blocks.splice(0..0, before);
        section.blocks.extend(after);
        if !section.blocks.is_empty() {
            self.document.sections.push(section);
        }
        Ok(())
    }

    /// A stretch of text that has a name in the list of the program, and pages of its own if it begins on a new one.
    fn stretch(&mut self, id: Id, page: &mut Id, open: &mut Open, flow: &mut Flow) -> Result<(), Error> {
        let Some((is_on_same_page, Some(own))) = self.section_of(id) else { return Ok(()) };
        if own == *page {
            return Ok(());
        }
        let new = if is_on_same_page {
            // Only its columns can be others.
            let new = self.again(|reader| reader.section(own, false))?.0.section;
            if new.columns == open.section.columns {
                return Ok(());
            }
            let section = Section {
                start: SectionStart::Continuous,
                page: open.section.page,
                columns: new.columns,
                page_numbers: open.section.page_numbers,
                ..Section::default()
            };
            Open { section, ..Open::default() }
        } else {
            *page = own;
            self.section(own, false)?.0
        };
        self.change(open, new, flow)
    }

    /// How wide the first column of a section is.
    fn width(&self, section: &Section) -> Length {
        let page = &section.page;
        let width = page.width - page.margins.left - page.margins.right;
        let columns = &section.columns;
        match columns.uneven.first() {
            Some(first) => first.width,
            None => {
                let gaps = columns.gap.scaled(i64::from(columns.count) - 1, 1);
                (width - gaps).scaled(1, i64::from(columns.count).max(1))
            }
        }
    }

    /// Where a text begins.
    pub(crate) fn story(&self, id: Option<Id>) -> Option<Story> {
        let mut numbers = self.objects.get(id, tag::STORY)?;
        numbers.content()?;
        Some(Story { first: numbers.story_ends()?.first })
    }

    /// Begins with a text, unless it stands in itself.
    fn enter(&mut self, id: Option<Id>) -> Result<Option<()>, Error> {
        let Some(id) = id.filter(|id| !self.stories.contains(id)) else { return Ok(None) };
        self.budget.depth(self.stories.len())?;
        self.stories.push(id);
        Ok(Some(()))
    }

    fn next_paragraph(&mut self, id: Id, seen: &mut HashSet<Id>) -> Result<Option<Raw<'a>>, Error> {
        self.budget.memory(size_of::<Id>() * 2)?;
        let len = self.objects.get(Some(id), tag::PARAGRAPH).map_or(0, |numbers| numbers.rest().len());
        self.budget.work(len + 1)?;
        self.budget.memory(len.saturating_mul(4))?;
        let raw = Some(id).filter(|&id| seen.insert(id)).and_then(|id| paragraphs::raw(self.objects, id));
        if raw.is_none() {
            // The next one is not there, or it is one that was there already.
            self.damage();
        }
        Ok(raw)
    }

    /// All paragraphs of a text that is not the main one.
    pub(crate) fn text(&mut self, id: Option<Id>, flow: &mut Flow) -> Result<Vec<Block>, Error> {
        let mut blocks = Vec::new();
        let first = self.story(id).and_then(|story| story.first);
        if self.enter(id)?.is_none() {
            self.damage();
            return Ok(blocks);
        }
        self.paragraphs(first, &mut HashSet::new(), flow, &mut blocks)?;
        self.stories.pop();
        Ok(blocks)
    }

    /// A paragraph and those after it.
    fn paragraphs(
        &mut self,
        first: Option<Id>,
        seen: &mut HashSet<Id>,
        flow: &mut Flow,
        blocks: &mut Vec<Block>,
    ) -> Result<(), Error> {
        let mut next = first;
        while let Some(id) = next {
            let Some(raw) = self.next_paragraph(id, seen)? else { break };
            next = raw.next;
            let mut read = self.paragraph(&raw, flow)?;
            self.budget.memory(read.blocks.len() * size_of::<Block>())?;
            blocks.append(&mut read.blocks);
        }
        Ok(())
    }

    /// The same for a text of which the numbers of lists begin anew.
    pub(crate) fn text_apart(&mut self, id: Option<Id>, flow: &mut Flow) -> Result<Vec<Block>, Error> {
        let counter = std::mem::take(&mut self.counter);
        let blocks = self.text(id, flow);
        self.counter = counter;
        blocks
    }

    /// A paragraph from what it says, with what stands before it.
    pub(crate) fn finish(
        &mut self,
        style: Option<usize>,
        raw: &Raw<'a>,
        flow: &Flow,
        mark: CharProps,
        inlines: Vec<docmeleon_text::Inline>,
    ) -> Result<Paragraph, Error> {
        let of = style.map(|at| &self.styles[at]);
        let stand = match of {
            Some(style) => raw.stand.clone().over(&style.stand),
            None => raw.stand.clone(),
        };
        let known = match stand.shown_bullet() {
            Some(id) => self.list(id)?,
            None => None,
        };
        let of = style.map(|at| &self.styles[at]);
        let mut full = stand.props(mark.size.or_else(|| of?.chars.size), known.is_some());
        full.left = full.left.map(|left| left + flow.shift[0]);
        full.right = full.right.map(|right| right + flow.shift[1]);
        let mut tabs = stand.tabs.and_then(|id| tab_stops(self.objects, id, flow.width)).unwrap_or_default();
        // Behind what stands before a paragraph the text begins at a tab stop, and one is where its other lines begin.
        let start = known.and_then(|_| stand.text_start());
        if let Some(start) = start.filter(|start| full.left != Some(*start + flow.shift[0])) {
            tabs.push(TabStop { position: start, ..TabStop::default() });
            tabs.sort_by_key(|tab| tab.position);
            tabs.dedup_by_key(|tab| tab.position);
        }
        for tab in &mut tabs {
            tab.position = tab.position + flow.shift[0];
        }
        let below = of.map_or(&self.document.default_paras, |style| &style.paras);
        full.tabs = Some(tabs);
        let mut paragraph = Paragraph {
            style: of.map(|style| style.id),
            props: full.beyond(below, &self.plain.1),
            mark,
            inlines,
            ..Paragraph::default()
        };
        let language = of.and_then(|style| style.chars.language.clone());
        if raw.stand.is_near {
            self.lose(What::ParagraphFormat, How::Approximated);
        }
        if let Some(Known { list: id, is_outline }) = known {
            let level = if is_outline { stand.level().clamp(1, 9) as u8 - 1 } else { 0 };
            let list = &mut self.document.lists[id.0 as usize];
            if let Some(level) = list.levels.get_mut(usize::from(level)).filter(|own| own.paras.is_empty()) {
                level.after = if start.is_some() { LabelEnd::Tab } else { LabelEnd::Space };
                level.paras =
                    ParaProps { left: full.left, first_line: full.first_line, ..ParaProps::default() };
            }
            let item = Item { list: id, level, start: None };
            self.counter.count(list, item);
            let inlines = self.counter.show(list, item, &paragraph.mark, language.as_deref());
            paragraph.label = Some(Label { inlines, item: Some(item) });
        }
        self.paragraph += 1;
        Ok(paragraph)
    }

    /// The style with this number, which the document gets with it if it did not have it.
    pub(crate) fn style(&mut self, id: Option<Id>) -> Result<Option<usize>, Error> {
        let Some(id) = id else { return Ok(None) };
        if let Some(&known) = self.known_styles.get(&id) {
            return Ok(known);
        }
        // Those that it is based on come first.
        let mut chain = Vec::new();
        let mut next = Some(id);
        while let Some(id) = next.filter(|id| !self.known_styles.contains_key(id)) {
            self.budget.memory(size_of::<Styled<'_>>() + size_of::<Style>() + 256)?;
            let own = styles::of_paragraphs(self.objects, id);
            next = own.as_ref().and_then(|own| own.base);
            // This also ends a circle.
            self.known_styles.insert(id, None);
            chain.push((id, own));
        }
        for (id, own) in chain.into_iter().rev() {
            let Some(own) = own else { continue };
            let base = own.base.and_then(|base| self.known_styles.get(&base).copied().flatten());
            let at = self.new_style(own, base)?;
            self.known_styles.insert(id, Some(at));
        }
        let known = self.known_styles.get(&id).copied().flatten();
        if known.is_none() {
            self.lose(What::Style, How::Dropped);
        }
        Ok(known)
    }

    fn new_style(&mut self, own: styles::Own<'a>, base: Option<usize>) -> Result<usize, Error> {
        self.budget.work(self.document.styles.len())?;
        let base = base.map(|at| &self.styles[at]);
        let mut stand = own.stand;
        if let Some(base) = base {
            stand = stand.over(&base.stand);
        }
        if stand.is_near && base.is_none_or(|base| !base.stand.is_near) {
            self.losses.add(What::ParagraphFormat, How::Approximated, Place::Document);
        }
        let plain = &self.plain;
        let chars = self.fonts.look(own.look, None);
        let is_near = self.fonts.is_near(own.look, &chars);
        let chars = chars.over(&self.document.default_chars).over(&plain.0);
        if is_near && base.is_none_or(|base| !base.is_near) {
            self.losses.add(What::CharacterFormat, How::Approximated, Place::Document);
        }
        let mut paras = stand.props(chars.size, stand.shown_bullet().is_some());
        let width = Length::points(468);
        let tabs = stand.tabs.and_then(|id| tab_stops(self.objects, id, width)).unwrap_or_default();
        paras.tabs = Some(tabs);
        let below = |chars: &CharProps, paras: &ParaProps| match base {
            Some(base) => (chars.beyond(&base.chars, &plain.0), paras.beyond(&base.paras, &plain.1)),
            None => {
                let defaults = (&self.document.default_chars, &self.document.default_paras);
                (chars.beyond(defaults.0, &plain.0), paras.beyond(defaults.1, &plain.1))
            }
        };
        let (own_chars, own_paras) = below(&chars, &paras);
        let style = Style {
            name: words(own.name),
            based_on: base.map(|base| base.id),
            chars: own_chars,
            paras: own_paras,
            ..Style::default()
        };
        // Documents in one file mostly have the same styles, each its own.
        let same = self.document.styles.iter().position(|known| *known == style);
        let id = StyleId(same.unwrap_or(self.document.styles.len()) as u32);
        if same.is_none() {
            self.document.styles.push(style);
        }
        self.styles.push(Styled { id, stand, chars, is_near, paras });
        Ok(self.styles.len() - 1)
    }

    /// The style for characters with this number.
    pub(crate) fn character_style(&mut self, id: Id) -> Result<Option<StyleId>, Error> {
        if let Some(known) = self.known_character_styles.get(&id) {
            return Ok(*known);
        }
        self.budget.work(self.document.styles.len())?;
        self.budget.memory(size_of::<Style>() + 256)?;
        let own = styles::of_characters(self.objects, id);
        let at = own.map(|(name, look)| {
            let style = Style {
                name: words(name),
                kind: StyleKind::Character,
                chars: self.fonts.look(look, None),
                ..Style::default()
            };
            let same = self.document.styles.iter().position(|known| *known == style);
            let at = same.unwrap_or(self.document.styles.len());
            if same.is_none() {
                self.document.styles.push(style);
            }
            StyleId(at as u32)
        });
        if at.is_none() {
            self.lose(What::Style, How::Dropped);
        }
        self.known_character_styles.insert(id, at);
        Ok(at)
    }

    /// The styles that nothing in the text has. Of more documents in a file it does not say whose they are, and so not what
    /// their fonts are.
    fn other_styles(&mut self) -> Result<(), Error> {
        if self.all_fonts.values().filter(|fonts| !fonts.is_empty()).count() != 1 {
            return Ok(());
        }
        if let Some(fonts) = self.all_fonts.values().find(|fonts| !fonts.is_empty()) {
            self.fonts = fonts.clone();
        }
        let losses = self.losses.clone();
        let all: Vec<Id> = self.objects.all(tag::STYLE).map(|(id, _)| id).collect();
        for id in all {
            self.style(Some(id))?;
        }
        self.losses = losses;
        // Which one comes after which stands there by name.
        let mut names: HashMap<String, StyleId> = HashMap::new();
        for (at, style) in self.document.styles.iter().enumerate() {
            names.entry(style.name.clone()).or_insert(StyleId(at as u32));
        }
        for style in &self.styles {
            let next = style.stand.next.and_then(|next| names.get(&words(next))).copied();
            self.document.styles[style.id.0 as usize].next = next.filter(|next| *next != style.id);
        }
        Ok(())
    }

    /// What the document says of itself.
    fn information(&mut self) {
        let read = || {
            let (_, mut numbers) = self.objects.all(tag::DESCRIPTION).next()?;
            numbers.u16()?;
            for _ in 0..4 {
                numbers.words()?;
            }
            numbers.skip(4 + 2)?;
            if !numbers.is_new() {
                // Two lists of letters that no line of Asian text begins or ends with.
                for _ in 0..2 {
                    let count = numbers.u16()?;
                    numbers.skip(2 * usize::from(count) + 2)?;
                }
            }
            numbers.u16()?;
            Some([numbers.words()?, numbers.words()?, numbers.words()?])
        };
        let Some(own) = read() else { return };
        let [comment, keywords, author] =
            own.map(|own| Some(words(own).trim().to_owned()).filter(|own| !own.is_empty()));
        let info = &mut self.document.info;
        (info.comment, info.keywords, info.author) = (comment, keywords, author);
    }
}

/// Something that stands in a row, with the one before it and the one after it.
type InRow = (Id, Option<Id>, Option<Id>);

/// What is in something, from the first to the last. Each names the one before it and the one after it.
fn in_order(own: &[InRow]) -> Vec<Id> {
    let next: HashMap<Id, Option<Id>> = own.iter().map(|&(id, _, next)| (id, next)).collect();
    let mut out = Vec::with_capacity(own.len());
    let mut seen = HashSet::new();
    let has_none_before =
        |&&(_, previous, _): &&InRow| previous.is_none_or(|previous| !next.contains_key(&previous));
    // Those that stand in no row come last.
    let starts = own.iter().filter(has_none_before).chain(own).map(|&(id, ..)| id);
    for start in starts {
        let mut at = Some(start);
        while let Some(id) = at.filter(|id| next.contains_key(id) && seen.insert(*id)) {
            out.push(id);
            at = next[&id];
        }
    }
    out
}

/// Whether nothing is in these blocks.
pub(crate) fn is_blank(blocks: &[Block]) -> bool {
    blocks.iter().all(|block| matches!(block, Block::Paragraph(own) if own.is_empty()))
}
