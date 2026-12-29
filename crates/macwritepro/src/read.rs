//! From a MacWrite Pro file to a document.

use std::collections::HashMap;
use std::iter::Peekable;
use std::ops::Range;
use std::sync::Arc;
use std::{slice, vec};

use docmeleon_core::{Budget, Error, How, Length, Limits, Losses, Place, What};
use docmeleon_packing::{charset, mac_font as fonts};
use docmeleon_text::{
    Block, Break, CharProps, Column, Columns, Document, Field, FieldKind, Inline, InlineKind, Note, NoteId,
    NumberKind, Page as Paper, ParaProps, Paragraph, Picture, PictureId, PictureKind, PlacedPicture, Section,
    SectionStart, Sides, Style, StyleId, StyleKind, TabStop,
};

use crate::chars::{self, Chars, HOLDS};
use crate::file::{self, File, Frame, Look, Parts, Shows, Sign, Story};
use crate::paras::{self, Paras};

/// The characters that end a paragraph.
const RETURN: u8 = 0x0d;
const COLUMN_BREAK: u8 = 0x0b;
const PAGE_BREAK: u8 = 0x0c;
const SECTION_END: u8 = 0x0e;

/// Reads the document in a file, and says what of it the document does not have.
pub fn read(file: &File<'_>, limits: &Limits) -> Result<(Document, Losses), Error> {
    let mut budget = Budget::new(limits);
    let parts = file.parts_within(&mut budget)?;
    let mut reader = Reader {
        file,
        parts: &parts,
        plain: (chars::plain(), paras::plain()),
        names: chars::names(&parts.fonts),
        styles: Vec::new(),
        without: Default::default(),
        rulers: Vec::new(),
        looks: Vec::new(),
        known: HashMap::new(),
        frames: Vec::new(),
        numbers: HashMap::new(),
        document: Document { default_tab: Some(Length::points(36)), ..Document::default() },
        losses: Losses::new(),
        budget,
        paragraph: 0,
        depth: 0,
    };
    reader.document()?;
    Ok((reader.document, reader.losses))
}

pub(crate) struct Reader<'a> {
    file: &'a File<'a>,
    parts: &'a Parts,
    /// What is so where nothing is said.
    plain: (CharProps, ParaProps),
    names: HashMap<u16, &'a str>,
    /// What each style for paragraphs comes to, and what holds without one.
    styles: Vec<(CharProps, ParaProps)>,
    without: (CharProps, ParaProps),
    rulers: Vec<Paras>,
    /// Looks in paragraphs of a style, and where they are by the numbers of both.
    looks: Vec<Said>,
    known: HashMap<(u16, Option<u16>), usize>,
    /// The frames that are not the main text, and whether they have been read.
    frames: Vec<(Placed<'a>, bool)>,
    /// Where the frames are that the text names.
    numbers: HashMap<u32, usize>,
    pub(crate) document: Document,
    losses: Losses,
    pub(crate) budget: Budget,
    paragraph: u64,
    /// How many texts the one that is read stands in.
    depth: usize,
}

/// A frame, and those within it.
#[derive(Clone, Copy)]
pub(crate) struct Placed<'a> {
    pub(crate) frame: &'a Frame,
    pub(crate) within: &'a [Frame],
}

/// What a look says beyond the style of its paragraph and its own.
struct Said {
    style: Option<StyleId>,
    props: CharProps,
    chars: Chars,
}

/// Frames of a page that stand by themselves, all in its upper or all in its lower half.
struct Beside {
    /// The first character of the page, or for the lower half that of the next one.
    start: usize,
    is_below: bool,
    frames: Vec<usize>,
}

type Free = Peekable<vec::IntoIter<Beside>>;

/// Which text is read.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Of {
    /// The main text.
    Main,
    /// One in a frame in or beside it.
    Inner,
    Band,
    Note,
}

/// Stretches of a text, for asking what holds at one place after another.
struct Runs<'a> {
    runs: &'a [(u16, u32)],
    at: usize,
    /// Where the stretch ends.
    end: u64,
}

impl Runs<'_> {
    fn new(runs: &[(u16, u32)]) -> Runs<'_> {
        Runs { runs, at: 0, end: runs.first().map_or(0, |run| run.1.into()) }
    }

    /// The number that holds at a place. It is not before the one asked for last.
    fn number(&mut self, place: usize) -> Option<u16> {
        while self.end <= place as u64 && self.at + 1 < self.runs.len() {
            self.at += 1;
            self.end += u64::from(self.runs[self.at].1);
        }
        self.runs.get(self.at).map(|run| run.0)
    }
}

/// How far a text has been read.
struct Cursor<'s> {
    text: &'s [u8],
    looks: Runs<'s>,
    rulers: Runs<'s>,
    signs: Peekable<slice::Iter<'s, Sign>>,
    from: usize,
}

impl Cursor<'_> {
    fn new(story: &Story) -> Cursor<'_> {
        Cursor {
            text: &story.text,
            looks: Runs::new(&story.looks),
            rulers: Runs::new(&story.rulers),
            signs: story.signs.iter().peekable(),
            from: 0,
        }
    }
}

/// A paragraph that is being read, and the blocks around it.
struct Open {
    style: Option<u16>,
    ruler: Option<usize>,
    paragraph: Paragraph,
    blocks: Vec<Block>,
    /// What stands in frames that the paragraph names.
    after: Vec<Block>,
    /// Something of it has become a block of its own.
    is_split: bool,
}

impl<'a> Reader<'a> {
    pub(crate) fn lose(&mut self, what: What, how: How) {
        self.losses.add(what, how, Place::Paragraph(self.paragraph));
    }

    pub(crate) fn damage(&mut self, count: usize) {
        for _ in 0..count {
            self.losses.add(What::Damage, How::Dropped, Place::Document);
        }
    }

    fn document(&mut self) -> Result<(), Error> {
        let parts = self.parts;
        self.damage(parts.damaged);
        if parts.names.iter().any(|name| !name.is_empty()) {
            self.losses.add(What::Info, How::Dropped, Place::Document);
        }
        self.styles()?;
        self.place_frames()?;
        let main = parts.pages.iter().flat_map(|page| &page.frames).find(|frame| frame.shows == Shows::Main);
        let main = match main {
            // A document with nothing but frames beside each other has no text of its own.
            Some(frame) => frame.block,
            None => self.file.longest_story(&mut self.budget)?,
        };
        let main = match main {
            Some(block) => self.file.story_within(block, &mut self.budget)?,
            None => Story::default(),
        };
        self.damage(main.damaged);

        let whole = [file::Section::default()];
        let sections = if parts.sections.is_empty() { &whole[..] } else { &parts.sections };
        let length: u64 = sections.iter().map(|section| u64::from(section.length)).sum();
        self.damage(usize::from(sections.len() > 1 && length != main.text.len() as u64));
        let bands = |section: &file::Section| section.bands[0] != section.bands[1];
        self.document.even_pages_differ = parts.facing && sections.iter().any(bands);
        self.document.mirrored_margins = parts.facing;
        let mut cursor = Cursor::new(&main);
        let mut free = self.free_frames();
        let mut end = 0u64;
        let mut before = None;
        for (number, from) in sections.iter().enumerate() {
            end += u64::from(from.length);
            let is_last = number + 1 == sections.len();
            let stop = if is_last { main.text.len() } else { main.text.len().min(end as usize) };
            self.budget.memory(size_of::<Section>())?;
            let mut section = self.section(from, before)?;
            before = Some(from);
            section.blocks = self.blocks(&mut cursor, stop, Of::Main, from.columns, &mut free)?;
            if is_last {
                for beside in free.by_ref() {
                    self.beside(&beside, &mut section.blocks)?;
                }
            }
            self.document.sections.push(section);
        }
        self.unread();
        Ok(())
    }

    /// Puts the styles in the document. The first one is what all begins with.
    fn styles(&mut self) -> Result<(), Error> {
        let parts = self.parts;
        let count = parts.styles.len() + parts.named_looks.len();
        let tabs: usize = parts.styles.iter().map(|style| style.ruler.tabs.len()).sum::<usize>()
            + parts.rulers.iter().map(|ruler| ruler.tabs.len()).sum::<usize>();
        let one = 2 * size_of::<Style>() + size_of::<(CharProps, ParaProps)>();
        self.budget.memory(count.saturating_mul(one) + 3 * tabs * size_of::<TabStop>())?;
        self.budget.memory(parts.rulers.len().saturating_mul(size_of::<Paras>()))?;
        self.rulers = parts.rulers.iter().map(Paras::new).collect();
        self.styles = Vec::with_capacity(count);
        for style in &parts.styles {
            let look = chars::chars(&Look { named: None, ..style.look }, &self.names, false);
            self.styles.push((look.props, Paras::new(&style.ruler).full(chars::size(&style.look))));
        }
        self.without = self.styles.first().cloned().unwrap_or_default();
        let (nothing, plain, first) =
            ((CharProps::default(), ParaProps::default()), &self.plain, &self.without);
        self.document.default_chars = first.0.beyond(&nothing.0, &plain.0);
        self.document.default_paras = first.1.beyond(&nothing.1, &plain.1);
        let mut styles = Vec::with_capacity(count);
        for (number, style) in parts.styles.iter().enumerate() {
            let own = &self.styles[number];
            // A style is not made from one that is made from it.
            let based_on = style.based_on.filter(|&base| {
                let mut at = Some(base);
                let mut steps = 0..parts.styles.len();
                while let (Some(next), Some(_)) = (at, steps.next()) {
                    if usize::from(next) == number {
                        return false;
                    }
                    at = match parts.styles.get(usize::from(next)) {
                        Some(style) => style.based_on,
                        None => return false,
                    };
                }
                at.is_none()
            });
            self.budget.work(parts.styles.len())?;
            let base = based_on.map_or(first, |base| &self.styles[usize::from(base)]);
            let next =
                style.next.map(usize::from).filter(|&next| next != number && next < parts.styles.len());
            styles.push(Style {
                name: style.name.clone(),
                based_on: based_on.map(|base| StyleId(base.into())),
                next: next.map(|next| StyleId(next as u32)),
                chars: own.0.beyond(&base.0, &plain.0),
                paras: own.1.beyond(&base.1, &plain.1),
                ..Style::default()
            });
        }
        for style in &parts.named_looks {
            styles.push(Style {
                name: style.name.clone(),
                kind: StyleKind::Character,
                chars: chars::chars(&style.look, &self.names, true).props,
                ..Style::default()
            });
        }
        self.document.styles = styles;
        Ok(())
    }

    /// Finds the frames that are to be read, and what is within each.
    fn place_frames(&mut self) -> Result<(), Error> {
        let lists = self.parts.pages.iter().map(|page| &page.frames[..]);
        for frames in std::iter::once(&self.parts.bands[..]).chain(lists) {
            self.budget.memory(frames.len() * 2 * size_of::<(Placed<'_>, bool)>())?;
            for (at, frame) in frames.iter().enumerate() {
                if matches!(frame.shows, Shows::Main | Shows::Cell(_)) {
                    continue;
                }
                let rest = &frames[at + 1..];
                let within = match frame.shows {
                    Shows::Table { .. } => {
                        rest.iter().position(|other| other.depth <= frame.depth).unwrap_or(rest.len())
                    }
                    _ => 0,
                };
                self.budget.work(within)?;
                self.numbers.entry(frame.number.into()).or_insert(self.frames.len());
                self.frames.push((Placed { frame, within: &rest[..within] }, false));
            }
        }
        Ok(())
    }

    /// The frames that stand by themselves, in the order in which a page is read: those of its upper half, its text, and the others.
    fn free_frames(&self) -> Free {
        let mut at = self.parts.bands.len();
        let mut free = Vec::new();
        for (number, page) in self.parts.pages.iter().enumerate() {
            let main = page.frames.iter().find(|frame| frame.shows == Shows::Main);
            let middle = |frame: &Frame| frame.edges[0] + frame.edges[2];
            let mut halves = [Vec::new(), Vec::new()];
            for frame in &page.frames {
                if matches!(frame.shows, Shows::Main | Shows::Cell(_)) {
                    continue;
                }
                if !frame.in_text && frame.shows != Shows::Note {
                    let is_below = main.is_some_and(|main| middle(frame) > middle(main));
                    halves[usize::from(is_below)].push(at);
                }
                at += 1;
            }
            let next = self.parts.pages.get(number + 1).map_or(usize::MAX, |next| next.start as usize);
            for (mut frames, (start, is_below)) in
                halves.into_iter().zip([(page.start as usize, false), (next, true)])
            {
                frames.sort_by_key(|&at| {
                    let [top, left, ..] = self.frames[at].0.frame.edges;
                    (top, left)
                });
                if !frames.is_empty() {
                    free.push(Beside { start, is_below, frames });
                }
            }
        }
        free.into_iter().peekable()
    }

    /// Says what no text has named.
    fn unread(&mut self) {
        for (Placed { frame, .. }, is_read) in &self.frames {
            let what = match frame.shows {
                _ if *is_read => continue,
                Shows::Note => What::Note,
                Shows::Band => What::Header,
                Shows::Comment => What::Comment,
                Shows::Picture(_) => What::Picture,
                Shows::Table { .. } => What::Table,
                _ => What::Object,
            };
            self.losses.add(what, How::Dropped, Place::Document);
        }
    }

    /// A section without its text.
    fn section(&mut self, from: &file::Section, before: Option<&file::Section>) -> Result<Section, Error> {
        let mut section = Section {
            start: match from.start {
                1 => SectionStart::Continuous,
                3 => SectionStart::EvenPage,
                4 => SectionStart::OddPage,
                _ => SectionStart::Page,
            },
            columns: self.columns(from),
            first_page: from.first_page.map(u32::from),
            first_page_differs: from.title_page && from.bands != [[0; 2]; 2],
            ..Section::default()
        };
        if before.is_none() {
            section.start = SectionStart::Page;
            section.first_page = section.first_page.filter(|&number| number != 1);
        }
        section.page_numbers = match from.number_kind {
            0 | 1 => NumberKind::Decimal,
            // This is what those in front of a book's text have.
            3 => {
                self.lose(What::Section, How::Approximated);
                NumberKind::LowerRoman
            }
            _ => {
                self.lose(What::Section, How::Dropped);
                NumberKind::Decimal
            }
        };
        let [mut even, mut odd] = from.bands;
        // The program goes by where a page is, and a document by its number.
        let first = self.parts.sections.first().and_then(|section| section.first_page).unwrap_or(1);
        if self.parts.facing && first.is_multiple_of(2) {
            std::mem::swap(&mut even, &mut odd);
        }
        section.page = self.paper(from);
        let differ = self.document.even_pages_differ;
        let was = before.map_or([[0; 2]; 2], |before| before.bands);
        for (is_footer, bands) in [&mut section.headers, &mut section.footers].into_iter().enumerate() {
            // One that goes on from the section before need not be said again.
            let had = was[0][is_footer] != 0 || was[1][is_footer] != 0;
            bands.other = self.band(odd[is_footer], had)?;
            if differ {
                bands.even = self.band(even[is_footer], had)?;
            }
        }
        Ok(section)
    }

    /// A header or a footer. An empty one ends that of the section before.
    fn band(&mut self, number: u32, had: bool) -> Result<Option<Vec<Block>>, Error> {
        let none = || had.then(|| vec![Block::Paragraph(Paragraph::default())]);
        if number == 0 {
            return Ok(none());
        }
        let at = self.numbers.get(&number).copied();
        let Some(at) = at.filter(|&at| self.frames[at].0.frame.shows == Shows::Band) else {
            self.damage(1);
            return Ok(none());
        };
        let was_read = std::mem::replace(&mut self.frames[at].1, true);
        let Some(block) = self.frames[at].0.frame.block else { return Ok(none()) };
        let losses = was_read.then(|| self.losses.clone());
        let blocks = self.story(block, Of::Band)?;
        // What is lost of it counts once.
        if let Some(losses) = losses {
            self.losses = losses;
        }
        Ok(Some(blocks))
    }

    fn columns(&mut self, from: &file::Section) -> Columns {
        let count = from.columns.clamp(1, 60);
        let mut columns = Columns { count, gap: from.gap.max(Length::ZERO), ..Columns::default() };
        let width = |edges: &[Length; 2]| edges[1] - edges[0];
        if count == 1 || from.edges.len() != usize::from(count) {
            return columns;
        }
        let mut uneven = Vec::with_capacity(from.edges.len());
        for (at, edges) in from.edges.iter().enumerate() {
            let gap = from.edges.get(at + 1).map_or(Length::ZERO, |next| next[0] - edges[1]);
            uneven.push(Column { width: width(edges), gap });
        }
        if uneven.iter().any(|column| column.width <= Length::ZERO || column.gap < Length::ZERO) {
            self.losses.add(What::Section, How::Replaced, Place::Paragraph(self.paragraph));
            return columns;
        }
        columns.gap = uneven[0].gap;
        columns.uneven = uneven;
        columns
    }

    /// The paper, with headers and footers in its margins.
    fn paper(&mut self, from: &file::Section) -> Paper {
        let Parts { mut width, height, margins: [top, bottom, mut left, right], facing, .. } = *self.parts;
        let half = width.scaled(1, 2);
        if facing && left >= half {
            // The width of two pages beside each other, and the left margin of the one at the right.
            width = half;
            left = left - half;
        }
        let high = |is_footer: usize| {
            let frames = from.bands.iter().filter_map(|bands| self.numbers.get(&bands[is_footer]));
            let edges = frames.map(|&at| self.frames[at].0.frame.edges);
            edges.map(|edges| edges[2] - edges[0]).max().unwrap_or(Length::ZERO).max(Length::ZERO)
        };
        let margins = Sides { top: top + high(0), right, bottom: bottom + high(1), left };
        let is_paper = |side: Length, margins: Length| {
            (Length::points(36)..=Length::points(72 * 200)).contains(&side) && side - margins > Length::ZERO
        };
        let is_known = is_paper(width, left + right) && is_paper(height, margins.top + margins.bottom);
        if !is_known || margins.map(|margin| margin < Length::ZERO) != Sides::default() {
            self.losses.add(What::Section, How::Replaced, Place::Paragraph(self.paragraph));
            return Paper::default();
        }
        Paper { width, height, margins, gutter: Length::ZERO, header: top, footer: bottom }
    }

    /// The text that begins in a block.
    pub(crate) fn story(&mut self, block: i32, of: Of) -> Result<Vec<Block>, Error> {
        self.budget.depth(self.depth)?;
        let story = self.file.story_within(block, &mut self.budget)?;
        self.damage(story.damaged);
        self.depth += 1;
        let mut none = Vec::new().into_iter().peekable();
        let blocks = self.blocks(&mut Cursor::new(&story), story.text.len(), of, 1, &mut none);
        self.depth -= 1;
        blocks
    }

    /// The paragraphs of a text up to a place, with the frames of its pages.
    fn blocks(
        &mut self,
        cursor: &mut Cursor<'_>,
        stop: usize,
        of: Of,
        columns: u16,
        free: &mut Free,
    ) -> Result<Vec<Block>, Error> {
        self.budget.work(stop.saturating_sub(cursor.from))?;
        let mut blocks: Vec<Block> = Vec::new();
        // Where the next paragraph starts.
        let mut start: Option<Break> = None;
        loop {
            let from = cursor.from.min(stop);
            let rest = &cursor.text[from..stop];
            let is_end = |byte: &u8| [RETURN, COLUMN_BREAK, PAGE_BREAK, SECTION_END].contains(byte);
            let length = rest.iter().position(is_end).unwrap_or(rest.len());
            let end = rest.get(length).copied();
            let next = match end {
                Some(COLUMN_BREAK) if columns > 1 => Some(Break::Column),
                Some(COLUMN_BREAK | PAGE_BREAK) => Some(Break::Page),
                _ => None,
            }
            .filter(|_| of == Of::Main);
            let is_last = end.is_none() || from + length + 1 >= stop && end == Some(SECTION_END);
            // A line with nothing but the break itself is no paragraph, unless a page or a column is empty with it.
            let is_break = next.is_some() || is_last && end == Some(SECTION_END);
            if length > 0 || !is_break || start.is_some() || blocks.is_empty() {
                let mut later = Vec::new();
                while let Some(beside) = free.next_if(|beside| beside.start <= from) {
                    // A break comes before what stands on the new page.
                    let is_later = start.is_some() && !beside.is_below;
                    self.beside(&beside, if is_later { &mut later } else { &mut blocks })?;
                }
                let own = self.paragraph(cursor, from..from + length, of, start)?;
                blocks.extend(own);
                blocks.append(&mut later);
            }
            start = next;
            cursor.from = from + length + 1;
            if is_last {
                while let Some(beside) = free.next_if(|beside| beside.is_below && beside.start <= cursor.from)
                {
                    self.beside(&beside, &mut blocks)?;
                }
                return Ok(blocks);
            }
        }
    }

    /// Adds what stands beside the main text.
    fn beside(&mut self, beside: &Beside, blocks: &mut Vec<Block>) -> Result<(), Error> {
        for &frame in &beside.frames {
            blocks.extend(self.free(frame)?);
        }
        Ok(())
    }

    /// A paragraph, or what it becomes if tables and other texts stand in it.
    fn paragraph(
        &mut self,
        cursor: &mut Cursor<'_>,
        range: Range<usize>,
        of: Of,
        start: Option<Break>,
    ) -> Result<Vec<Block>, Error> {
        let Range { start: from, end } = range;
        let rulers = &self.parts.rulers;
        let ruler = cursor.rulers.number(from).map(usize::from).filter(|&ruler| ruler < rulers.len());
        self.damage(usize::from(ruler.is_none() && !cursor.text.is_empty()));
        let style = ruler.and_then(|ruler| self.parts.rulers[ruler].style);
        let style = style.filter(|&style| self.styles.len() > style.into());
        let mut open = Open {
            style,
            ruler,
            paragraph: Paragraph::default(),
            blocks: Vec::new(),
            after: Vec::new(),
            is_split: false,
        };
        let mut last = None;
        for (at, &byte) in cursor.text[from..end].iter().enumerate() {
            let number = cursor.looks.number(from + at);
            let look = match last {
                Some((known, look)) if known == number => look,
                _ => {
                    let look = self.look(number, style)?;
                    self.lose_of(look);
                    last = Some((number, look));
                    look
                }
            };
            if byte == 0 {
                while cursor.signs.next_if(|sign| sign.place < (from + at) as u64).is_some() {
                    self.damage(1);
                }
                let sign = cursor.signs.next_if(|sign| sign.place == (from + at) as u64);
                self.sign(sign.copied(), look, of, &mut open)?;
            } else {
                self.character(byte, look, &mut open)?;
            }
        }
        let look = self.look(cursor.looks.number(end), style)?;
        open.paragraph.mark = self.looks[look].props.clone();
        let is_empty = open.paragraph.inlines.is_empty() && open.is_split;
        if !is_empty {
            self.close(&mut open)?;
        }
        let Open { mut blocks, after, .. } = open;
        blocks.extend(after);
        if start.is_some() && !matches!(blocks.first(), Some(Block::Paragraph(_))) {
            blocks.insert(0, Block::Paragraph(Paragraph::default()));
        }
        if let Some(Block::Paragraph(first)) = blocks.first_mut() {
            match start {
                Some(Break::Page) => first.props.page_break_before = Some(true),
                Some(Break::Column) => {
                    let (style, props) = first
                        .inlines
                        .first()
                        .map_or((None, &first.mark), |inline| (inline.style, &inline.props));
                    let kind = InlineKind::Break(Break::Column);
                    let inline = Inline { style, props: props.clone(), ..Inline::new(kind) };
                    first.inlines.insert(0, inline);
                }
                None => {}
            }
        }
        Ok(blocks)
    }

    /// Makes a block of the paragraph so far.
    fn close(&mut self, open: &mut Open) -> Result<(), Error> {
        let mut paragraph = std::mem::take(&mut open.paragraph);
        self.stand(open.ruler, open.style, &mut paragraph)?;
        self.budget.memory(size_of::<Block>())?;
        open.blocks.push(Block::Paragraph(paragraph));
        self.paragraph += 1;
        Ok(())
    }

    /// Says how a paragraph stands.
    fn stand(
        &mut self,
        ruler: Option<usize>,
        style: Option<u16>,
        paragraph: &mut Paragraph,
    ) -> Result<(), Error> {
        paragraph.style = style.map(|style| StyleId(style.into()));
        let Some(paras) = ruler.map(|ruler| &self.rulers[ruler]) else { return Ok(()) };
        let base = style.map_or(&self.without, |style| &self.styles[usize::from(style)]);
        let tabs = paras.props.tabs.as_ref().map_or(0, Vec::len);
        self.budget.memory(2 * tabs * size_of::<TabStop>())?;
        let first = paragraph.inlines.first().map_or(&paragraph.mark, |first| &first.props);
        let props = paras.full(first.size.or(base.0.size).unwrap_or(Length::points(12)));
        paragraph.props = props.beyond(&base.1, &self.plain.1);
        if paras.loses || paras.has_lines() {
            self.lose(What::ParagraphFormat, How::Approximated);
        }
        Ok(())
    }

    /// What a look comes to in a paragraph of this style.
    fn look(&mut self, number: Option<u16>, style: Option<u16>) -> Result<usize, Error> {
        let number = number.unwrap_or(u16::MAX);
        if let Some(&look) = self.known.get(&(number, style)) {
            return Ok(look);
        }
        self.budget.memory(2 * size_of::<Said>())?;
        let base = &style.map_or(&self.without, |style| &self.styles[usize::from(style)]).0;
        let said = match self.parts.looks.get(usize::from(number)) {
            Some(look) => {
                let named = look.named.map(usize::from).filter(|&named| named < self.parts.named_looks.len());
                let style = named.map(|named| self.parts.styles.len() + named);
                let below = style.map(|style| self.document.styles[style].chars.over(base));
                let chars = chars::chars(look, &self.names, false);
                let props = chars.props.beyond(below.as_ref().unwrap_or(base), &self.plain.0);
                Said { style: style.map(|style| StyleId(style as u32)), props, chars }
            }
            // It looks as its paragraph does.
            None => Said {
                style: None,
                props: CharProps::default(),
                chars: Chars { loses: vec![(What::Damage, How::Dropped)], ..Chars::default() },
            },
        };
        self.looks.push(said);
        self.known.insert((number, style), self.looks.len() - 1);
        Ok(self.looks.len() - 1)
    }

    fn character(&mut self, byte: u8, look: usize, open: &mut Open) -> Result<(), Error> {
        let Chars { bits, font, .. } = self.looks[look].chars;
        let letter = match byte {
            b'\t' => return self.inline(InlineKind::Tab, look, open),
            0x0a => return self.inline(InlineKind::LineBreak, look, open),
            0x1f => '\u{ad}',
            b' ' if bits & HOLDS != 0 => '\u{a0}',
            b'-' if bits & HOLDS != 0 => '\u{2011}',
            0x11..=0x14 if font == Some(fonts::CHICAGO) => fonts::CHICAGO_SIGNS[usize::from(byte - 0x11)],
            _ if byte.is_ascii_control() => {
                self.lose(What::Character, How::Dropped);
                return Ok(());
            }
            // Codes that only the font can show.
            _ if byte != b' ' && font.is_some_and(fonts::has_signs) => {
                char::from_u32(0xf000 + u32::from(byte)).unwrap_or(charset::UNKNOWN)
            }
            _ => charset::old_mac_roman(byte),
        };
        let said = &self.looks[look];
        if let Some(Inline { style, props, kind: InlineKind::Text(text), .. }) =
            open.paragraph.inlines.last_mut()
            && *style == said.style
            && *props == said.props
        {
            text.push(letter);
            return Ok(());
        }
        self.inline(InlineKind::Text(letter.to_string()), look, open)
    }

    /// Adds something with this look.
    fn inline(&mut self, kind: InlineKind, look: usize, open: &mut Open) -> Result<(), Error> {
        self.budget.memory(size_of::<Inline>())?;
        let Said { style, props, .. } = &self.looks[look];
        open.paragraph.inlines.push(Inline { style: *style, props: props.clone(), ..Inline::new(kind) });
        Ok(())
    }

    /// Says what is lost of a look.
    fn lose_of(&mut self, look: usize) {
        for &(what, how) in &self.looks[look].chars.loses {
            self.losses.add(what, how, Place::Paragraph(self.paragraph));
        }
    }

    /// Adds what a sign in the text stands for.
    fn sign(&mut self, sign: Option<Sign>, look: usize, of: Of, open: &mut Open) -> Result<(), Error> {
        let Some(sign) = sign else {
            self.damage(1);
            return Ok(());
        };
        let field = |kind| InlineKind::Field(Field { kind, result: Vec::new() });
        let (kind, how) = match sign.kind {
            1 => (field(FieldKind::PageNumber), None),
            2 => return self.note(sign.value, look, of, open),
            3 if of == Of::Note => (InlineKind::NoteNumber, None),
            3 => {
                self.lose(What::Note, How::Dropped);
                return Ok(());
            }
            4 => return self.named(sign.value, look, of, open),
            // In which form, and whether it is that of today, is not known.
            6 => (field(FieldKind::Date), Some(How::Approximated)),
            7 => (field(FieldKind::Time), Some(How::Approximated)),
            8 => (field(FieldKind::Word("FILENAME".to_owned())), Some(How::Approximated)),
            9 => (InlineKind::Text(self.parts.revision.to_string()), Some(How::Replaced)),
            10 => (field(FieldKind::SectionNumber), Some(How::Approximated)),
            _ => {
                self.lose(What::Field, How::Dropped);
                return Ok(());
            }
        };
        if let Some(how) = how {
            self.lose(What::Field, how);
        }
        self.inline(kind, look, open)
    }

    /// Finds the frame with a number, for once.
    fn take(&mut self, number: u32) -> Option<Placed<'a>> {
        let &at = self.numbers.get(&number)?;
        let (placed, is_read) = &mut self.frames[at];
        (!std::mem::replace(is_read, true)).then_some(*placed)
    }

    fn note(&mut self, number: u32, look: usize, of: Of, open: &mut Open) -> Result<(), Error> {
        let frame = if matches!(of, Of::Main | Of::Inner) { self.take(number) } else { None };
        let block =
            frame.filter(|placed| placed.frame.shows == Shows::Note).and_then(|note| note.frame.block);
        let Some(block) = block else {
            self.lose(What::Note, How::Dropped);
            return Ok(());
        };
        self.budget.memory(size_of::<Note>())?;
        let id = self.document.notes.len();
        self.document.notes.push(Note::default());
        let paragraph = self.paragraph;
        self.document.notes[id].blocks = self.story(block, Of::Note)?;
        self.paragraph = paragraph;
        self.inline(InlineKind::Note(NoteId(id as u32)), look, open)
    }

    /// Adds a frame that stands in the text.
    fn named(&mut self, number: u32, look: usize, of: Of, open: &mut Open) -> Result<(), Error> {
        let Some(placed) = self.take(number) else {
            self.lose(What::Object, How::Dropped);
            return Ok(());
        };
        let of = if of == Of::Main { Of::Inner } else { of };
        match &placed.frame.shows {
            Shows::Picture(_) => {
                if let Some(kind) = self.picture(placed.frame)? {
                    if !placed.frame.in_line {
                        self.lose(What::Picture, How::Approximated);
                    }
                    self.inline(kind, look, open)?;
                }
            }
            Shows::Table { .. } => {
                if !open.paragraph.inlines.is_empty() {
                    self.close(open)?;
                }
                open.is_split = true;
                let ruler = open.ruler.map(|ruler| self.rulers[ruler].props.clone()).unwrap_or_default();
                let table = self.table(placed, &ruler, of)?;
                open.blocks.extend(table.map(Block::Table));
            }
            _ => {
                let blocks = self.frame(placed, of)?;
                open.is_split |= !blocks.is_empty();
                open.after.extend(blocks);
            }
        }
        Ok(())
    }

    /// What stands in a frame that no text names, as paragraphs of its own.
    fn free(&mut self, at: usize) -> Result<Vec<Block>, Error> {
        let (placed, is_read) = &mut self.frames[at];
        let placed = *placed;
        if std::mem::replace(is_read, true) {
            return Ok(Vec::new());
        }
        match &placed.frame.shows {
            Shows::Picture(_) => {
                let Some(kind) = self.picture(placed.frame)? else { return Ok(Vec::new()) };
                self.lose(What::Picture, How::Approximated);
                self.budget.memory(size_of::<Block>() + size_of::<Inline>())?;
                self.paragraph += 1;
                let inlines = vec![Inline::new(kind)];
                Ok(vec![Block::Paragraph(Paragraph { inlines, ..Paragraph::default() })])
            }
            Shows::Table { .. } => {
                let table = self.table(placed, &ParaProps::default(), Of::Inner)?;
                if table.is_some() {
                    self.lose(What::Table, How::Approximated);
                }
                Ok(table.map(Block::Table).into_iter().collect())
            }
            _ => self.frame(placed, Of::Inner),
        }
    }

    /// The text of a frame, for among the paragraphs.
    fn frame(&mut self, placed: Placed<'a>, of: Of) -> Result<Vec<Block>, Error> {
        let frame = placed.frame;
        let mut blocks = match (&frame.shows, frame.block) {
            (Shows::Comment, _) => {
                self.lose(What::Comment, How::Dropped);
                return Ok(Vec::new());
            }
            (Shows::Text, Some(block)) => self.story(block, of)?,
            _ => Vec::new(),
        };
        let is_empty = |block: &Block| matches!(block, Block::Paragraph(p) if p.inlines.is_empty());
        if blocks.iter().all(is_empty) {
            blocks.clear();
        }
        self.lose(What::Object, if blocks.is_empty() { How::Dropped } else { How::Approximated });
        Ok(blocks)
    }

    fn picture(&mut self, frame: &Frame) -> Result<Option<InlineKind>, Error> {
        let Shows::Picture(picture) = &frame.shows else { return Ok(None) };
        let Some(block) = frame.block else {
            // A frame with only its lines and its colour, as a drawing.
            self.lose(What::Object, How::Dropped);
            return Ok(None);
        };
        let [top, left, bottom, right] = frame.edges;
        let room = frame.room.map(|room| room.max(Length::ZERO));
        // What the frame shows of the picture.
        let along = |from: Length, to: Length, side: Length| {
            let shown = to.min(side) - from.max(Length::ZERO);
            (shown, [-from.min(Length::ZERO), (to - side).max(Length::ZERO)])
        };
        let [from_top, from_left, to_bottom, to_right] = picture.edges;
        let (width, [cut_left, cut_right]) = along(from_left, to_right, right - left - room[1] - room[3]);
        let (height, [cut_top, cut_bottom]) = along(from_top, to_bottom, bottom - top - room[0] - room[2]);
        let data = self.file.picture_within(block, picture.length, &mut self.budget)?;
        if data.is_empty() || width <= Length::ZERO || height <= Length::ZERO {
            self.lose(What::Picture, How::Dropped);
            return Ok(None);
        }
        if frame.line.is_shown() || frame.fill.is_some_and(chars::is_seen) {
            self.lose(What::Picture, How::Approximated);
        }
        self.budget.memory(size_of::<Picture>())?;
        let id = PictureId(self.document.pictures.len() as u32);
        self.document.pictures.push(Picture { kind: PictureKind::Pict, data: Arc::from(data) });
        Ok(Some(InlineKind::Picture(PlacedPicture {
            width: Some(width),
            height: Some(height),
            crop: Sides { top: cut_top, right: cut_right, bottom: cut_bottom, left: cut_left },
            ..PlacedPicture::new(id)
        })))
    }
}
