//! From a file to a document.

use std::collections::HashMap;

use docmeleon_core::{Budget, Error, How, Length, Limits, Losses, Place, What};
use docmeleon_packing::windows_font;
use docmeleon_text::{
    Block, Break, CharProps, Counter, Document, Font, FontFamily, Inline, InlineKind, Item, LabelEnd, Note,
    NoteId, NoteKind, NumbersAgain, ParaProps, Paragraph, Section, SectionStart, Style, StyleId, TabStop,
};

use crate::codes::{self, Cursor, number};
use crate::file::{File, Node, Parts, find};
use crate::frames::{Beside, Frame, Frames};
use crate::letters::{Letters, Next};
use crate::lists::{self, Counts, Leading};
use crate::pages::{self, Layout, Numbers, bands_of, is_blank};
use crate::styles::{self, Indents, Look};

/// How far tab stops are apart if a layout does not say it.
const USUAL_TAB: Length = Length::twips(720);

/// Reads the document in a file, and says what of it the document does not have.
pub fn read(file: &File<'_>, limits: &Limits) -> Result<(Document, Losses), Error> {
    let mut budget = Budget::new(limits);
    let parts = file.parts(&mut budget)?;
    budget.memory(parts.nodes.len().saturating_mul(size_of::<Frame<'_>>() + size_of::<Layout<'_>>()))?;
    budget.work(file.data().len())?;
    let mut reader = Reader {
        parts: &parts,
        plain: (styles::plain_chars(), styles::plain_paras()),
        styles: Vec::new(),
        names: HashMap::new(),
        usual: None,
        fonts: HashMap::new(),
        layouts: pages::layouts(&parts),
        frames: Frames::of(&parts, file.data()),
        objects: HashMap::new(),
        pictures: HashMap::new(),
        pages_ahead: 0,
        counter: Counter::new(),
        document: Document::default(),
        losses: Losses::new(),
        budget,
        paragraph: 0,
        depth: 0,
    };
    reader.document()?;
    Ok((reader.document, reader.losses))
}

pub(crate) struct Reader<'a> {
    pub(crate) parts: &'a Parts<'a>,
    /// What is so where nothing is said.
    pub(crate) plain: (CharProps, ParaProps),
    pub(crate) styles: Vec<Styled>,
    /// The styles by their names as they are in the file.
    names: HashMap<Vec<u8>, usize>,
    /// The style of paragraphs that name none.
    usual: Option<usize>,
    /// What is known of fonts by their names as they are in the file.
    fonts: HashMap<Vec<u8>, Letters>,
    pub(crate) layouts: Vec<Layout<'a>>,
    pub(crate) frames: Frames<'a>,
    /// Where pictures are by their own numbers, and those that the document has.
    pub(crate) objects: HashMap<i64, usize>,
    pub(crate) pictures: HashMap<usize, Option<(docmeleon_text::PictureId, bool)>>,
    /// How much higher the numbers of pages are than those that they have by themselves.
    pub(crate) pages_ahead: i64,
    counter: Counter,
    pub(crate) document: Document,
    pub(crate) losses: Losses,
    pub(crate) budget: Budget,
    paragraph: u64,
    /// How many texts the one that is read stands in.
    depth: usize,
}

/// A style of the file.
pub(crate) struct Styled {
    pub(crate) id: StyleId,
    /// What it says, with all that a style can say.
    pub(crate) look: Look,
    /// What it and the document come to.
    pub(crate) chars: CharProps,
    paras: ParaProps,
    /// The set of characters of its font.
    pub(crate) letters: Letters,
    leading: Option<Leading>,
    /// Which list it is of, and at what level.
    item: Option<Item>,
    level: u8,
}

/// Which text is read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Of {
    /// The main text.
    Main,
    /// One in a frame or a cell.
    Inner,
    Band,
    Note,
}

/// What holds for a whole text.
#[derive(Clone, Debug)]
pub(crate) struct Flow {
    pub(crate) of: Of,
    /// The tab stops of its page or its frame.
    pub(crate) tabs: Vec<TabStop>,
    /// How much further in its left and right edges are than those of the page's text.
    pub(crate) shift: [Length; 2],
    /// The left margin of the page.
    pub(crate) left: Length,
    /// Numbers of pages are left out of it.
    pub(crate) hides_numbers: bool,
    /// The numbers of pages in it.
    pub(crate) numbers: Numbers,
    counts: Counts,
    /// The next paragraph starts a page or a column.
    pub(crate) start: Option<Break>,
}

/// What a paragraph says of how it stands, beyond its style.
#[derive(Clone, Debug, Default)]
pub(crate) struct Marks {
    pub(crate) alignment: Option<docmeleon_text::Alignment>,
    pub(crate) indents: Option<Indents>,
    pub(crate) spacing: Option<docmeleon_text::LineSpacing>,
    pub(crate) tabs: Option<Vec<TabStop>>,
}

impl Flow {
    pub(crate) fn new(of: Of) -> Flow {
        Flow {
            of,
            tabs: Vec::new(),
            shift: [Length::ZERO; 2],
            left: Length::ZERO,
            hides_numbers: false,
            numbers: Numbers::default(),
            counts: Counts::default(),
            start: None,
        }
    }

    /// For a text in a frame or a cell of this one.
    pub(crate) fn inner(&self) -> Flow {
        let of = if self.of == Of::Main { Of::Inner } else { self.of };
        Flow { left: self.left, hides_numbers: self.hides_numbers, numbers: self.numbers, ..Flow::new(of) }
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
        self.information();
        self.number_pictures();
        // The first page says which layout it has.
        let pages = find(&parts.nodes, "pg");
        let lines = pages.map_or(&[][..], |node| node.values.get(1..).unwrap_or_default());
        let named = |name: &[u8]| self.layouts.iter().position(|layout| layout.name == name);
        let first = lines.first().and_then(|line| named(name_of_layout(line)?));
        let layout = first.or_else(|| named(b"Standard")).unwrap_or(0);
        if self.layouts.is_empty() {
            // It is in the style sheet, which is a file by itself.
            self.layouts.push(Layout::none());
            self.lose(What::Section, How::Dropped);
        }
        self.styles(layout)?;
        self.notes();
        let sides = |layout: &Layout<'_>| layout.has_left_bands();
        self.document.even_pages_differ = self.layouts.iter().any(sides) || self.has_bands_of_one_side();
        self.document.mirrored_margins = self.layouts[layout].is_mirrored();

        // Of each page the number of its last paragraph, which is the place of the first one after it.
        self.budget.memory(lines.len() * size_of::<usize>())?;
        let mut starts: Vec<usize> =
            lines.iter().map(|line| usize::try_from(number(line)).unwrap_or(0)).collect();
        starts.pop();
        self.main(layout, &starts, !lines.is_empty())?;
        self.unread();
        Ok(())
    }

    /// The main text. `starts` has the first paragraph of each page after the first, if the file says where pages start.
    fn main(&mut self, layout: usize, starts: &[usize], knows_pages: bool) -> Result<(), Error> {
        let mut cursor = self.parts.text;
        let mut layout = layout;
        let mut section = self.section(layout, Some(1), false)?;
        let mut flow = Flow::new(Of::Main);
        flow.tabs = self.layouts[layout].tabs();
        flow.left = self.layouts[layout].margin();
        let mut free = self.free_frames(starts, self.layouts[layout].height()).into_iter().peekable();
        let mut at = 0;
        // The number of the page that is read, and where in the section it starts.
        let (mut page, mut page_start) = (1, 0);
        let mut marked = [0; 2];
        let mut next: Option<Next<'a>> = None;
        while let Some(style) = cursor.paragraph() {
            if let Some(Next::Layout(name)) = next {
                // Another layout, on a new page.
                let of = self.layouts.iter().position(|layout| layout.name == name);
                if of.is_none() {
                    self.lose(What::Section, How::Dropped);
                }
                layout = of.unwrap_or(layout);
                let page = starts.iter().position(|&start| start == at).map(|page| page + 2);
                let new = self.section(layout, page, true)?;
                self.document.sections.push(std::mem::replace(&mut section, new));
                flow.tabs = self.layouts[layout].tabs();
                flow.left = self.layouts[layout].margin();
                flow.start = None;
                page_start = 0;
            }
            let started = starts[page - 1..].iter().take_while(|&&start| start <= at).count();
            page += started;
            let is_start = started > 0 || !knows_pages || flow.start == Some(Break::Page);
            if is_start {
                page_start = section.blocks.len();
            }
            let mut later = Vec::new();
            while let Some(beside) = free.next_if(|beside: &Beside| beside.start <= at) {
                let blocks = self.beside(&beside, &flow)?;
                // A break comes before what stands on the new page.
                let is_later = flow.start.is_some() && !beside.is_below;
                if is_later { &mut later } else { &mut section.blocks }.extend(blocks);
                if is_start && beside.is_below {
                    // It stands on the page before.
                    page_start = section.blocks.len();
                }
            }
            let mut read = self.paragraph(&mut cursor, style, &mut flow)?;
            self.budget.memory(read.blocks.len() * size_of::<Block>())?;
            self.keep_with_previous(read.keeps_with_previous, &mut section.blocks);
            section.blocks.append(&mut read.blocks);
            section.blocks.append(&mut later);
            if !read.bands.is_empty() {
                self.new_bands(read.bands, &mut section, page_start, page, &mut marked)?;
                page_start = 0;
            }
            next = read.next;
            at += 1;
        }
        for beside in free {
            let blocks = self.beside(&beside, &flow)?;
            section.blocks.extend(blocks);
        }
        if section.blocks.is_empty() {
            section.blocks.push(Block::Paragraph(Paragraph::default()));
        }
        if !cursor.is_whole() {
            self.damage();
        }
        self.document.sections.push(section);
        Ok(())
    }

    /// Headers and footers that begin on a page. `start` is where that starts in the section, and `page` its number. `marked` has the
    /// page of the last header in the text, and of the last footer.
    fn new_bands(
        &mut self,
        bands: Vec<(u8, Vec<Block>, Numbers)>,
        section: &mut Section,
        start: usize,
        page: usize,
        marked: &mut [usize; 2],
    ) -> Result<(), Error> {
        const HEADER: u8 = 1;
        const LEFT: u8 = 4;
        const RIGHT: u8 = 8;
        if start > 0 {
            self.budget.memory(size_of::<Section>())?;
            let mut blocks = section.blocks.split_off(start);
            let is_new = takes_break(&mut blocks);
            let new = Section {
                start: if is_new { SectionStart::Page } else { SectionStart::Continuous },
                page: section.page,
                columns: section.columns.clone(),
                page_numbers: section.page_numbers,
                blocks,
                ..Section::default()
            };
            self.document.sections.push(std::mem::replace(section, new));
        }
        let before = !self.document.sections.is_empty();
        let differs = section.first_page_differs;
        let mut numbers = Numbers::default();
        for (bits, blocks, own) in bands {
            let is_footer = bits & HEADER == 0;
            let bands = bands_of(section, is_footer);
            let sides = if self.document.even_pages_differ { bits & (LEFT | RIGHT) } else { RIGHT };
            // Of more than one on a page the last one holds.
            let is_again = std::mem::replace(&mut marked[usize::from(is_footer)], page) == page;
            let is_other =
                |old: &Option<Vec<Block>>| old.as_ref().is_some_and(|old| !is_blank(old) && *old != blocks);
            let is_lost = is_again
                && (sides & LEFT != 0 && is_other(&bands.even)
                    || sides & RIGHT != 0 && is_other(&bands.other));
            if sides & LEFT != 0 {
                bands.even = Some(blocks.clone());
            }
            if sides & RIGHT != 0 {
                bands.first = differs.then(|| blocks.clone()).or(bands.first.take());
                bands.other = Some(blocks);
            }
            if is_lost {
                self.lose(What::Header, How::Dropped);
            }
            numbers.kind = numbers.kind.or(own.kind);
            numbers.start = numbers.start.or(own.start);
        }
        if numbers.kind.is_some() {
            self.numbers_of_pages(section, numbers, Some(page), before);
        }
        Ok(())
    }

    /// Whether the text has headers or footers for only the left or only the right pages.
    fn has_bands_of_one_side(&self) -> bool {
        let text = self.parts.text.rest();
        let is_one = |mark: &[u8]| {
            let bits = match mark[3] {
                b'<' if mark[4] == b'*' => mark[5].wrapping_sub(0x20),
                byte => byte,
            };
            matches!(&mark[..3], b"<:H" | b"<:h") && matches!(bits & 12, 4 | 8)
        };
        text.windows(6).any(is_one)
    }

    fn keep_with_previous(&mut self, keeps: bool, blocks: &mut [Block]) {
        if let (true, Some(Block::Paragraph(last))) = (keeps, blocks.last_mut()) {
            last.props.keep_with_next = Some(true);
        }
    }

    /// All paragraphs of a text that is not the main one.
    pub(crate) fn story(&mut self, cursor: &mut Cursor<'a>, flow: &mut Flow) -> Result<Vec<Block>, Error> {
        self.budget.depth(self.depth)?;
        self.depth += 1;
        let blocks = self.paragraphs(cursor, flow);
        self.depth -= 1;
        blocks
    }

    /// The same for a text of which the numbers of lists begin anew.
    pub(crate) fn counted_apart(
        &mut self,
        cursor: &mut Cursor<'a>,
        flow: &mut Flow,
    ) -> Result<Vec<Block>, Error> {
        let counter = std::mem::take(&mut self.counter);
        let blocks = self.story(cursor, flow);
        self.counter = counter;
        blocks
    }

    fn paragraphs(&mut self, cursor: &mut Cursor<'a>, flow: &mut Flow) -> Result<Vec<Block>, Error> {
        let mut blocks = Vec::new();
        while let Some(style) = cursor.paragraph() {
            let mut read = self.paragraph(cursor, style, flow)?;
            if !read.bands.is_empty() {
                self.lose(What::Header, How::Dropped);
            }
            self.keep_with_previous(read.keeps_with_previous, &mut blocks);
            blocks.append(&mut read.blocks);
        }
        Ok(blocks)
    }

    /// The style with this name, or that of paragraphs without any.
    pub(crate) fn style(&mut self, name: Option<&[u8]>) -> Result<Option<usize>, Error> {
        let Some(name) = name else { return Ok(self.usual) };
        if let Some(&at) = self.names.get(name) {
            return Ok(Some(at));
        }
        // Its style sheet is a file by itself.
        self.budget.memory(size_of::<Styled>() + size_of::<Style>() + 4 * name.len())?;
        self.losses.add(What::Style, How::Dropped, Place::Paragraph(self.paragraph));
        let id = StyleId(self.document.styles.len() as u32);
        let style = Style { name: self.words(name), ..Style::default() };
        self.document.styles.push(style);
        self.names.insert(name.into(), self.styles.len());
        self.styles.push(Styled {
            id,
            look: Look::default(),
            chars: self.document.default_chars.clone(),
            paras: self.document.default_paras.clone(),
            letters: Letters::new(self.parts.set),
            leading: None,
            item: None,
            level: 0,
        });
        Ok(Some(self.styles.len() - 1))
    }

    /// Words of the file as text.
    pub(crate) fn words(&self, bytes: &[u8]) -> String {
        crate::letters::words(self.parts.set, bytes)
    }

    /// A paragraph from its marks, with what stands before it.
    pub(crate) fn finish(
        &mut self,
        style: Option<usize>,
        marks: &Marks,
        flow: &mut Flow,
        mark: CharProps,
        inlines: Vec<Inline>,
    ) -> Paragraph {
        let of = style.map(|at| &self.styles[at]);
        let full = paras(of, marks, &flow.tabs, flow.shift, self.document.default_tab);
        let below = of.map_or(&self.document.default_paras, |style| &style.paras);
        let mut paragraph = Paragraph {
            style: of.map(|style| style.id),
            props: full.beyond(below, &self.plain.1),
            mark,
            inlines,
            ..Paragraph::default()
        };
        if full.tabs.is_none() && below.tabs.as_ref().is_some_and(|tabs| !tabs.is_empty()) {
            paragraph.props.tabs = Some(Vec::new());
        }
        if let (Some(at), Some(style)) = (style, of) {
            let n = flow.counts.count(at, style.leading.as_ref(), style.level);
            if let Some(mut item) = style.item {
                let list = &self.document.lists[item.list.0 as usize];
                item.start = n.filter(|&n| n != self.counter.next(list, item.list, item.level));
                self.counter.count(list, item);
                let language = style.chars.language.as_deref();
                let inlines = self.counter.show(list, item, &paragraph.mark, language);
                paragraph.label = Some(docmeleon_text::Label { inlines, item: Some(item) });
                if style.leading.as_ref().is_some_and(|leading| leading.is_near) {
                    self.losses.add(What::List, How::Approximated, Place::Paragraph(self.paragraph));
                }
            }
        }
        self.paragraph += 1;
        paragraph
    }

    /// Adds a note, and gives its number.
    pub(crate) fn note(&mut self, blocks: Vec<Block>) -> Result<NoteId, Error> {
        self.budget.memory(2 * size_of::<Note>())?;
        // Those at the end of the text are said to be so for all of them.
        let kind = if self.has_endnotes() { NoteKind::Endnote } else { NoteKind::Footnote };
        self.document.notes.push(Note { kind, mark: None, blocks });
        Ok(NoteId(self.document.notes.len() as u32 - 1))
    }

    fn has_endnotes(&self) -> bool {
        find(&self.parts.nodes, "fopts").is_some_and(|node| node.number(0) & 1 != 0)
    }

    /// How notes are numbered.
    fn notes(&mut self) {
        let Some(node) = find(&self.parts.nodes, "fopts") else { return };
        let numbers =
            if self.has_endnotes() { &mut self.document.endnotes } else { &mut self.document.footnotes };
        numbers.start = u32::try_from(node.number(1)).ok().filter(|&n| (1..10_000).contains(&n)).unwrap_or(1);
        if node.number(0) & 2 != 0 {
            numbers.again = NumbersAgain::Page;
        }
    }

    /// What the document says of itself.
    fn information(&mut self) {
        let Some(node) = find(&self.parts.nodes, "desc") else { return };
        let words =
            |line: usize| Some(self.words(node.words(line)).trim().to_owned()).filter(|own| !own.is_empty());
        let (comment, keywords) = (words(0), words(14));
        // Fields that somebody gave a name and a meaning.
        let others = (1..=4).chain(15..=18).filter(|&line| words(line).is_some()).count();
        (self.document.info.comment, self.document.info.keywords) = (comment, keywords);
        for _ in 0..others {
            self.losses.add(What::Info, How::Dropped, Place::Document);
        }
    }

    /// What is known of a font by its name, which the document also gets if it says more than that.
    pub(crate) fn font(&mut self, name: &[u8], family: Option<u8>) -> Letters {
        if let Some(known) = self.fonts.get(name) {
            return known.clone();
        }
        let (text, set) = windows_font::name(&codes::plain(name));
        let text = text.trim_matches(|c: char| c.is_control() || c.is_whitespace());
        let letters = Letters {
            name: (!text.is_empty()).then(|| text.into()),
            set: set.unwrap_or(self.parts.set),
            has_signs: windows_font::has_signs(text),
        };
        let mut font = Font::by_name(text);
        let family = family.map_or(FontFamily::Unknown, |byte| FontFamily::from_windows(byte >> 4));
        if family != FontFamily::Unknown && family != font.family && !text.is_empty() {
            (font.family, font.is_fixed) = (family, None);
            self.document.fonts.push(font);
        }
        self.fonts.insert(name.into(), letters.clone());
        letters
    }

    /// Puts the styles in the document.
    fn styles(&mut self, layout: usize) -> Result<(), Error> {
        let parts = self.parts;
        let tags: Vec<&'a Node<'a>> = parts.nodes.iter().filter(|node| node.name == b"tag").collect();
        self.budget
            .memory(tags.len().saturating_mul(2 * (size_of::<Styled>() + size_of::<Style>() + 200)))?;
        for (at, tag) in tags.iter().enumerate() {
            self.names.entry(codes::plain(tag.words(0))).or_insert(at);
            self.names.entry(tag.words(0).into()).or_insert(at);
        }
        self.usual = self.usual_style(&tags)?;

        let layout_tabs = self.layouts[layout].tabs();
        self.document.default_tab = Some(styles::regular(&layout_tabs).unwrap_or(USUAL_TAB));
        let leadings: Vec<_> = tags.iter().map(|tag| Leading::of(tag, parts.set)).collect();
        let (lists, items) = lists::lists(&leadings);
        self.budget
            .memory(lists.iter().map(|list| list.levels.len() * size_of::<docmeleon_text::Level>()).sum())?;
        self.document.lists = lists;
        for (at, ((tag, leading), item)) in tags.iter().zip(leadings).zip(items).enumerate() {
            let look = Look::of(tag);
            let letters = self.font(tag.child("fnt").map_or(&[], |font| font.words(0)), None);
            for &(what, how) in &look.loses {
                self.losses.add(what, how, Place::Document);
            }
            let item = item.map(|(list, level)| Item { list, level, start: None });
            self.styles.push(Styled {
                id: StyleId(at as u32),
                chars: CharProps { font: letters.name.clone(), ..look.chars.clone() },
                look,
                paras: ParaProps::default(),
                letters,
                leading,
                item,
                level: lists::outline_level(tag),
            });
        }
        // What holds for all is what the usual style has.
        let usual = self.usual.and_then(|at| self.styles.get(at));
        self.document.default_chars = CharProps {
            font: usual.and_then(|style| style.chars.font.clone()),
            size: usual.and_then(|style| style.chars.size),
            language: self.language().map(Into::into),
            ..CharProps::default()
        };
        let tabs = own_tabs(&layout_tabs, None, self.document.default_tab);
        self.document.default_paras = ParaProps { tabs, ..ParaProps::default() };
        for (at, tag) in tags.iter().enumerate() {
            let style = &mut self.styles[at];
            style.chars = style.chars.over(&self.document.default_chars);
            let style = &self.styles[at];
            let full = paras(
                Some(style),
                &Marks::default(),
                &layout_tabs,
                [Length::ZERO; 2],
                self.document.default_tab,
            );
            if let (Some(item), Some(leading)) = (style.item, &style.leading) {
                let list = &mut self.document.lists[item.list.0 as usize];
                let level = &mut list.levels[usize::from(item.level)];
                let has_room = leading.has_tab || leading.room > 0 || style.look.indents.first > 0;
                level.after = if has_room { LabelEnd::Tab } else { LabelEnd::Nothing };
                level.paras =
                    ParaProps { left: full.left, first_line: full.first_line, ..ParaProps::default() };
            }
            let next = tag.after.first().and_then(|name| self.names.get(*name)).filter(|&&next| next != at);
            self.document.styles.push(Style {
                name: self.words(tag.words(0)),
                next: next.map(|&next| StyleId(next as u32)),
                chars: style.chars.beyond(&self.document.default_chars, &self.plain.0),
                paras: full.beyond(&self.document.default_paras, &self.plain.1),
                item: style.item,
                ..Style::default()
            });
            self.styles[at].paras = full.over(&self.document.default_paras);
        }
        Ok(())
    }

    /// The style of paragraphs that name none: that with the name that the program gives it, or else that of its first key, if no
    /// paragraph names that.
    fn usual_style(&mut self, tags: &[&Node<'_>]) -> Result<Option<usize>, Error> {
        const FIRST_KEY: i64 = 2;
        if let Some(&at) = self.names.get(&b"Body Text"[..]) {
            return Ok(Some(at));
        }
        let Some(at) = tags.iter().position(|tag| tag.number(1) == FIRST_KEY) else { return Ok(None) };
        let mark = [b"@", tags[at].words(0), b"@"].concat();
        let text = self.parts.text.rest();
        self.budget.work(text.len())?;
        Ok((!text.windows(mark.len()).any(|part| part == mark)).then_some(at))
    }

    /// The language of the text.
    fn language(&mut self) -> Option<&'static str> {
        const LANGUAGES: [&str; 23] = [
            "en-US", "en-GB", "fr-FR", "fr-CA", "it-IT", "es-ES", "de-DE", "nl-NL", "nb-NO", "sv-SE",
            "da-DK", "pt-PT", "fi-FI", "en-US", "de-CH", "el-GR", "pt-BR", "en-AU", "pl-PL", "ru-RU",
            "ca-ES", "nn-NO", "nl-NL",
        ];
        let at = usize::try_from(find(&self.parts.nodes, "lang")?.number(0)).ok()?.checked_sub(1)?;
        LANGUAGES.get(at).copied()
    }
}

/// The name of the layout on the line of a page: what stands between nine numbers and a tab.
fn name_of_layout(line: &[u8]) -> Option<&[u8]> {
    let line = line.split(|&byte| byte == b'\t').next()?;
    line.splitn(10, |&byte| byte == b' ').nth(9)
}

/// How a paragraph stands, with all that can be said of it.
fn paras(
    style: Option<&Styled>,
    marks: &Marks,
    tabs: &[TabStop],
    shift: [Length; 2],
    default_tab: Option<Length>,
) -> ParaProps {
    let mut props = style.map_or_else(ParaProps::default, |style| style.look.paras.clone());
    let leading = style.and_then(|style| style.leading.as_ref());
    let Indents { all, first, rest, right } =
        marks.indents.or(style.map(|style| style.look.indents)).unwrap_or_default();
    let own = marks.tabs.as_deref().or(style.and_then(|style| style.look.tabs.as_deref())).unwrap_or(tabs);
    let mut stop = None;
    props.left = Some(Length::twips(all + rest) + shift[0]);
    props.first_line = Some(Length::twips(first - rest));
    if let Some(leading) = leading {
        // What stands before the text begins at the edge of the paragraph, and the text where the first line does.
        props.first_line = Some(Length::twips(-rest));
        let start = if first > 0 { first } else { leading.room };
        if start > 0 && start != rest {
            stop = Some(Length::twips(all + start) + shift[0]);
        }
    }
    props.right = Some(Length::twips(right) + shift[1]);
    if shift[0] == Length::ZERO {
        props.tabs = own_tabs(own, stop, default_tab);
    } else {
        let shifted: Vec<_> =
            own.iter().map(|tab| TabStop { position: tab.position + shift[0], ..*tab }).collect();
        props.tabs = own_tabs(&shifted, stop, default_tab);
    }
    if marks.alignment.is_some() {
        props.alignment = marks.alignment;
    }
    if marks.spacing.is_some() {
        props.line_spacing = marks.spacing;
    }
    if let Some(level) = style.map(|style| style.level).filter(|&level| level > 0) {
        props.outline_level = Some(level);
    }
    props
}

/// The tab stops that have to be said: none, if they are those that are there by themselves.
fn own_tabs(tabs: &[TabStop], stop: Option<Length>, default_tab: Option<Length>) -> Option<Vec<TabStop>> {
    let near = |a: Length, b: Length| (a - b).smallest().abs() <= Length::points(1).smallest();
    let is_usual = styles::regular(tabs).zip(default_tab).is_some_and(|(step, default)| near(step, default));
    let mut own = if is_usual { Vec::new() } else { tabs.to_vec() };
    if let Some(position) = stop {
        own.push(TabStop { position, ..TabStop::default() });
        own.sort_by_key(|tab| tab.position);
        own.dedup_by_key(|tab| tab.position);
    }
    Some(own)
}

/// What came of a paragraph.
pub(crate) struct Read<'a> {
    /// The paragraph, and what stands in frames that it names.
    pub(crate) blocks: Vec<Block>,
    /// Headers and footers that begin here: which they are, what is in them, and the numbers that they show.
    pub(crate) bands: Vec<(u8, Vec<Block>, Numbers)>,
    pub(crate) next: Option<Next<'a>>,
    pub(crate) keeps_with_previous: bool,
}

/// Takes the break to a new page from the start of these blocks, if there is one.
fn takes_break(blocks: &mut [Block]) -> bool {
    let Some(Block::Paragraph(own)) = blocks.first_mut() else { return false };
    let has_break = own.inlines.first().is_some_and(|first| first.kind == InlineKind::Break(Break::Page));
    if has_break {
        own.inlines.remove(0);
    }
    has_break
}
