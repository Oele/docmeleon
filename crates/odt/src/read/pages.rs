//! Pages: their size, their headers and footers, and where a section of the document starts.
//!
//! A file has pages of a kind, a master page, and a paragraph says that it begins on one of another kind. A document has sections. What
//! LibreOffice calls a section, a stretch of text with columns of its own, is another one of these.

use std::collections::HashMap;
use std::rc::Rc;

use docmeleon_core::{Error, How, Length, Unit, What};
use docmeleon_packing::xml::{Element, Event, Node, Xml};
use docmeleon_text::{
    Block, Column, Columns, InlineKind, NumberKind, Page, ParaProps, Paragraph, Row, Section, SectionStart,
    Sides,
};

use super::Reader;
use super::list::number_kind;
use super::sheet::Family;
use super::story::{Flow, Where};
use crate::names::Of;
use crate::units;

/// A header or footer, and how much of the file it takes.
#[derive(Clone)]
pub(super) struct Band {
    blocks: Rc<Vec<Block>>,
    weight: usize,
}

impl Band {
    fn empty() -> Band {
        Band { blocks: Rc::default(), weight: 0 }
    }

    fn is(&self, other: &Band) -> bool {
        Rc::ptr_eq(&self.blocks, &other.blocks)
    }
}

/// The headers or the footers of a kind of pages: on all pages, on left ones, and on the first.
#[derive(Clone, Default)]
struct Bands {
    other: Option<Band>,
    even: Option<Band>,
    first: Option<Band>,
}

impl Bands {
    fn is_none(&self) -> bool {
        self.other.is_none() && self.even.is_none() && self.first.is_none()
    }
}

/// A kind of pages.
pub(super) struct Master {
    name: String,
    layout: String,
    next: Option<String>,
    headers: Bands,
    footers: Bands,
}

/// Which pages a layout is for.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Usage {
    #[default]
    All,
    Left,
    Right,
    Mirrored,
}

/// The margins of a page that says none, for which the standard has no word: 2 cm, as in LibreOffice.
const USUAL_MARGIN: Length = Length::from_smallest(720_000);

/// What pages are like, but for what is on them.
#[derive(Clone, Debug, PartialEq)]
struct Layout {
    page: Page,
    columns: Columns,
    /// The first column starts within the edge of the text.
    is_shifted: bool,
    numbers: NumberKind,
    usage: Usage,
    header: Area,
    footer: Area,
}

impl Default for Layout {
    fn default() -> Layout {
        let usual = USUAL_MARGIN;
        let margins = Sides { top: usual, right: usual, bottom: usual, left: usual };
        Layout {
            page: Page { margins, ..Page::default() },
            columns: Columns::default(),
            is_shifted: false,
            numbers: NumberKind::default(),
            usage: Usage::default(),
            header: Area::default(),
            footer: Area::default(),
        }
    }
}

/// How high a header or footer is at least, and the room between it and the text.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Area {
    least: Length,
    gap: Length,
    /// The header may take that room.
    is_dynamic: bool,
}

/// A section with the headers and footers that it has.
struct Made {
    section: Section,
    headers: Bands,
    footers: Bands,
    is_mirrored: bool,
}

/// The pages of the text, as far as it has come.
#[derive(Default)]
pub(super) struct Pages {
    masters: Vec<Master>,
    layouts: HashMap<String, Layout>,
    made: Vec<Made>,
    master: Option<usize>,
    /// The columns of the stretch of text that is open, if there is one.
    stretch: Option<Stretch>,
    /// Such a stretch has started or ended since the last text.
    is_between: bool,
    /// The pages after the first of the section that is open are not like that, and the text has not said where that one ends.
    has_other_pages: bool,
}

/// A stretch of text with columns of its own.
#[derive(Clone, Default)]
pub(super) struct Stretch {
    /// The style that says what they are like: how wide they are depends on the page that is there then.
    style: Option<String>,
    pub(super) count: u16,
}

/// What a paragraph or a table says of the page that it starts on.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Turn<'s> {
    pub(super) master: Option<&'s str>,
    pub(super) number: Option<u32>,
    pub(super) is_break: bool,
}

impl<'a> Reader<'a> {
    /// The kinds of pages, with their headers and footers.
    pub(super) fn masters(&mut self, xml: &mut Xml<'a, Of>) -> Result<(), Error> {
        self.make_styles()?;
        for (name, node) in self.sheet.common.layouts.iter().chain(&self.sheet.automatic.layouts) {
            self.budget.memory(size_of::<Layout>() + name.len() + 5000)?;
            self.pages.layouts.insert(name.clone(), layout(node));
        }
        while let Some(event) = xml.next() {
            let element = match event {
                Event::Start(element) => element,
                Event::End => break,
                Event::Text(_) => continue,
            };
            if !element.is(Of::Style, "master-page") {
                xml.skip();
                continue;
            }
            let said = |name: &str| element.get(name).filter(|name| !name.is_empty()).map(str::to_owned);
            let mut master = Master {
                name: said("name").unwrap_or_default(),
                layout: said("page-layout-name").unwrap_or_default(),
                next: said("next-style-name"),
                headers: Bands::default(),
                footers: Bands::default(),
            };
            self.budget.memory(size_of::<Master>() + 100)?;
            while let Some(event) = xml.next() {
                match event {
                    Event::Start(element) => self.band(xml, &element, &mut master)?,
                    Event::End => break,
                    Event::Text(_) => {}
                }
            }
            self.pages.masters.push(master);
        }
        Ok(())
    }

    fn band(
        &mut self,
        xml: &mut Xml<'a, Of>,
        element: &Element<'a, Of>,
        master: &mut Master,
    ) -> Result<(), Error> {
        let (headers, footers) = (&mut master.headers, &mut master.footers);
        let to = match element.name {
            "header" => &mut headers.other,
            "header-left" => &mut headers.even,
            "header-first" => &mut headers.first,
            "footer" => &mut footers.other,
            "footer-left" => &mut footers.even,
            "footer-first" => &mut footers.first,
            _ => {
                xml.skip();
                return Ok(());
            }
        };
        if element.get("display") == Some("false") {
            xml.skip();
            return Ok(());
        }
        let start = xml.place();
        let mut blocks = Vec::new();
        self.blocks(xml, &mut blocks, &mut Flow::new(Where::Band))?;
        *to = Some(Band { blocks: Rc::new(blocks), weight: xml.place() - start });
        Ok(())
    }

    fn find_master(&self, name: &str) -> Option<usize> {
        self.pages.masters.iter().position(|master| master.name == name)
    }

    /// The kind of the pages after the first one of this kind, if that is another.
    fn follower(&self, master: usize) -> Option<usize> {
        let next = self.pages.masters[master].next.as_deref()?;
        self.find_master(next).filter(|next| *next != master)
    }

    fn layout(&self, master: Option<usize>) -> Layout {
        let known = master.and_then(|at| self.pages.layouts.get(&self.pages.masters[at].layout));
        known.cloned().unwrap_or_default()
    }

    /// Goes to the page that a paragraph or a table at the edge of the text wants, with the text until there in `out`. Whether it still
    /// has to say that it starts a page.
    pub(super) fn turn(&mut self, out: &mut Vec<Block>, turn: Turn) -> Result<bool, Error> {
        let wanted = turn.master.and_then(|name| self.find_master(name));
        if self.pages.made.is_empty() {
            let master = wanted
                .or_else(|| self.find_master("Standard"))
                .or(if self.pages.masters.is_empty() { None } else { Some(0) });
            self.start_section(master, turn.number, true)?;
            return Ok(turn.is_break);
        }
        let is_between = std::mem::replace(&mut self.pages.is_between, false);
        if let Some(master) = wanted {
            let is_other = self.pages.master != Some(master);
            // One whose pages after the first are of another kind begins with a first page again.
            let is_first = is_other || self.follower(master).is_some();
            if is_first || turn.number.is_some() {
                self.end_section(out);
                self.start_section(Some(master), turn.number, is_first)?;
                return Ok(false);
            }
        }
        let is_break = turn.is_break || wanted.is_some();
        let next = self.pages.master.and_then(|master| self.follower(master));
        if is_break && let Some(next) = next.filter(|next| self.follower(*next) != self.pages.master) {
            // The kind of the first page ends where the text says that another begins.
            let is_same = self.pages.master.is_some_and(|master| self.are_alike(master, next));
            self.pages.master = Some(next);
            if !is_same {
                self.pages.has_other_pages = false;
                self.end_section(out);
                self.start_section(Some(next), None, false)?;
                return Ok(false);
            }
        }
        if is_between {
            let (columns, is_shifted) = self.columns_now(self.pages.master, self.page_now());
            if is_shifted {
                self.lose(What::Section, How::Approximated);
            }
            if out.is_empty() {
                if let Some(made) = self.pages.made.last_mut() {
                    made.section.columns = columns;
                }
                return Ok(is_break);
            }
            self.end_section(out);
            if let Some(last) = self.pages.made.last() {
                let start = if is_break { SectionStart::Page } else { SectionStart::Continuous };
                let Section { page, page_numbers, .. } = last.section;
                let section = Section { start, page, page_numbers, columns, ..Section::default() };
                let mut bands = [last.headers.clone(), last.footers.clone()];
                bands.iter_mut().for_each(|bands| bands.first = None);
                let [headers, footers] = bands;
                let made = Made { section, headers, footers, is_mirrored: last.is_mirrored };
                self.budget.memory(size_of::<Made>())?;
                self.pages.made.push(made);
            }
            return Ok(false);
        }
        Ok(is_break)
    }

    /// The text until here is that of the last section.
    pub(super) fn end_section(&mut self, out: &mut Vec<Block>) {
        if std::mem::take(&mut self.pages.has_other_pages) {
            // The document has one kind of pages for them all.
            self.lose(What::Section, How::Approximated);
        }
        if let Some(made) = self.pages.made.last_mut() {
            made.section.blocks = std::mem::take(out);
        }
    }

    /// A stretch of text with its own columns starts or ends. What was open before.
    pub(super) fn stretch(&mut self, stretch: Option<Stretch>) -> Option<Stretch> {
        let of = |stretch: &Option<Stretch>, page: &Reader| {
            stretch
                .as_ref()
                .map_or_else(|| page.layout(page.pages.master).columns.count, |stretch| stretch.count)
        };
        // One column in the midst of one column is no other section. Others begin at the top again.
        self.pages.is_between |= of(&stretch, self) > 1 || of(&self.pages.stretch, self) > 1;
        std::mem::replace(&mut self.pages.stretch, stretch)
    }

    fn page_now(&self) -> Page {
        self.pages.made.last().map_or_else(Page::default, |made| made.section.page)
    }

    /// The width between the margins of the page that is open.
    pub(super) fn text_width(&self) -> Length {
        let page = self.page_now();
        page.width - page.margins.left - page.margins.right
    }

    /// How wide the text there is: that width, or as wide as a column. None if the columns are not all as wide.
    pub(super) fn whole_width(&self) -> Option<Length> {
        let columns = self.columns_now(self.pages.master, self.page_now()).0;
        let count = i64::from(columns.count.max(1));
        let gaps = columns.gap.scaled(count - 1, 1);
        columns.uneven.is_empty().then(|| (self.text_width() - gaps).max(Length::ZERO).scaled(1, count))
    }

    /// The columns that the style of a stretch of text says, on a page that is so wide.
    fn section_columns(&self, name: Option<&str>, width: Length) -> (Columns, bool) {
        let columns = self
            .sheet
            .find(Family::Section, name, |said| said.child("columns").map(|said| columns(said, width)));
        columns.unwrap_or_default()
    }

    /// A stretch of text of a style.
    pub(super) fn stretch_of(&self, style: Option<&str>) -> Stretch {
        let count = self.section_columns(style, Length::ZERO).0.count;
        Stretch { style: style.map(str::to_owned), count }
    }

    /// The columns of the text that is on pages of a kind now, and whether the first has room at its left.
    fn columns_now(&self, master: Option<usize>, page: Page) -> (Columns, bool) {
        match &self.pages.stretch {
            Some(stretch) => self.section_columns(
                stretch.style.as_deref(),
                page.width - page.margins.left - page.margins.right,
            ),
            None => {
                let layout = self.layout(master);
                (layout.columns, layout.is_shifted)
            }
        }
    }

    /// A page of the first of these kinds, with the headers of them all, and whether these make it less certain where the text begins.
    fn page_of(&self, kinds: &[usize]) -> (Page, bool) {
        let mut page = kinds.first().map_or_else(Page::default, |kind| self.layout(Some(*kind)).page);
        let mut is_guess = false;
        let mut push = |is_footer: bool| {
            let bands = |kind: usize| {
                let master = &self.pages.masters[kind];
                if is_footer { &master.footers } else { &master.headers }
            };
            // The layout of a kind without one does not say where it stands.
            let from = kinds.iter().find(|kind| !bands(**kind).is_none())?;
            let layout = self.layout(Some(*from));
            let (area, margin) = match is_footer {
                true => (layout.footer, layout.page.margins.bottom),
                false => (layout.header, layout.page.margins.top),
            };
            let all = kinds.iter().map(|kind| bands(*kind));
            let all = all.flat_map(|bands| [&bands.other, &bands.first, &bands.even]);
            let text = all.flatten().map(|band| self.height(&band.blocks)).max().unwrap_or_default();
            // A header that is higher than there is room for pushes the text away, here and in the document.
            let room = if area.is_dynamic { Length::ZERO } else { text + area.gap };
            is_guess |= room > area.least && area.gap > Length::ZERO;
            // A footer stands at the top of its room, so there may be more below it than the margin.
            let rest = if is_footer { area.least - area.gap - text } else { Length::ZERO };
            let has_gap = area.gap > Length::ZERO;
            let edge = margin + if has_gap { rest.max(Length::ZERO) } else { Length::ZERO };
            Some((margin + if has_gap { room.max(area.least) } else { area.least }, edge))
        };
        if let Some((margin, edge)) = push(false) {
            (page.margins.top, page.header) = (margin, edge);
        }
        if let Some((margin, edge)) = push(true) {
            (page.margins.bottom, page.footer) = (margin, edge);
        }
        (page, is_guess)
    }

    /// Whether the text takes the same place on pages of two kinds.
    fn are_alike(&self, one: usize, other: usize) -> bool {
        let (a, b) = (self.layout(Some(one)), self.layout(Some(other)));
        let is_near = |one: Length, other: Length| (one - other).max(other - one) < Length::points(1);
        let (p, q) = (self.page_of(&[one]).0.margins, self.page_of(&[other]).0.margins);
        let (one, other) = (&self.pages.masters[one], &self.pages.masters[other]);
        let has_same = |one: &Bands, other: &Bands| one.is_none() == other.is_none();
        let (m, n) = (a.page.margins, b.page.margins);
        // They are so too if one has more in a header that pushes the text away.
        let top = is_near(p.top, q.top)
            || has_same(&one.headers, &other.headers) && a.header == b.header && m.top == n.top;
        let bottom = is_near(p.bottom, q.bottom)
            || has_same(&one.footers, &other.footers) && a.footer == b.footer && m.bottom == n.bottom;
        let sides = is_near(m.left, n.left) && is_near(m.right, n.right)
            || [a.usage, b.usage] != [Usage::All; 2] && is_near(m.left, n.right) && is_near(m.right, n.left);
        top && bottom && sides && is_near(a.page.width, b.page.width) && is_near(a.page.height, b.page.height)
    }

    /// About how high text is, by the sizes that it has.
    fn height(&self, blocks: &[Block]) -> Length {
        let usual = &self.document.default_paras;
        let paragraph = |p: &Paragraph| {
            let (chars, paras) = self.usual_of(p.style);
            let of_style = chars.size.or(self.document.default_chars.size).unwrap_or(Length::points(12));
            let texts = p.inlines.iter().filter(|inline| !matches!(inline.kind, InlineKind::Bookmark(_)));
            let size = texts.map(|inline| inline.props.size.unwrap_or(of_style)).max();
            let room = |own: &dyn Fn(&ParaProps) -> Option<Length>| {
                own(&p.props).or(own(&paras)).or(own(usual)).unwrap_or_default()
            };
            size.or(p.mark.size).unwrap_or(of_style).scaled(115, 100)
                + room(&|paras| paras.above)
                + room(&|paras| paras.below)
        };
        blocks.iter().fold(Length::ZERO, |sum, block| {
            sum + match block {
                Block::Paragraph(p) => paragraph(p),
                Block::Table(table) => {
                    let of = |row: &Row| {
                        let text = row.cells.iter().map(|cell| self.height(&cell.blocks)).max();
                        text.unwrap_or_default() + row.padding.top + row.padding.bottom
                    };
                    table.rows.iter().fold(Length::ZERO, |sum, row| sum + of(row))
                }
            }
        })
    }

    /// Starts a section on pages of a kind. If it `is_first` the pages before were of another.
    fn start_section(
        &mut self,
        master: Option<usize>,
        number: Option<u32>,
        is_first: bool,
    ) -> Result<(), Error> {
        self.budget.memory(size_of::<Made>())?;
        self.pages.master = master;
        let layout = self.layout(master);
        let (columns, is_shifted) = self.columns_now(master, layout.page);
        if is_shifted {
            self.lose(What::Section, How::Approximated);
        }
        let mut section = Section {
            columns,
            page: layout.page,
            first_page: number,
            page_numbers: layout.numbers,
            ..Section::default()
        };
        self.pages.is_between = false;
        let Some(master) = master else {
            let none = Bands::default;
            self.pages.made.push(Made { section, headers: none(), footers: none(), is_mirrored: false });
            return Ok(());
        };
        let weight = |bands: &Bands| {
            [&bands.other, &bands.even, &bands.first].into_iter().flatten().map(|b| b.weight).sum::<usize>()
        };
        let of = |at: usize| &self.pages.masters[at];
        self.budget.work(weight(&of(master).headers) + weight(&of(master).footers))?;
        let next = self.follower(master);
        let kinds = [Some(master), next];
        let (mut page, is_guess) = self.page_of(&kinds.into_iter().flatten().collect::<Vec<_>>());
        section.page = page;
        if is_guess {
            self.lose(What::Section, How::Approximated);
        }
        self.pages.has_other_pages = next.is_some_and(|next| !self.are_alike(master, next));
        let of = |at: usize| &self.pages.masters[at];
        let mut is_mirrored = layout.usage == Usage::Mirrored;
        let mut takes_turns = false;
        let (mut headers, mut footers) = (of(master).headers.clone(), of(master).footers.clone());
        if let Some(next) = next {
            let (after, usage) = (self.layout(Some(next)), layout.usage);
            if self.follower(next) == Some(master) && [Usage::Left, Usage::Right].contains(&usage) {
                // Two kinds that take turns: one for left and one for right pages.
                let (right, left) = if usage == Usage::Right { (master, next) } else { (next, master) };
                takes_turns = true;
                // Where only right pages have one, left ones have an empty one.
                let pair = |right: &Bands, left: &Bands| Bands {
                    other: right.other.clone(),
                    even: left
                        .other
                        .clone()
                        .or(left.even.clone())
                        .or(right.other.as_ref().map(|_| Band::empty())),
                    first: None,
                };
                headers = pair(&of(right).headers, &of(left).headers);
                footers = pair(&of(right).footers, &of(left).footers);
                let (a, b) = (page.margins, after.page.margins);
                is_mirrored = a.left != a.right && (a.left, a.right) == (b.right, b.left);
                if !is_mirrored && (a.left, a.right) != (b.left, b.right) {
                    self.lose(What::Section, How::Approximated);
                }
            } else {
                let one = |own: Bands, after: &Bands| {
                    let is_left = usage == Usage::Left;
                    let first = own.first.or(if is_left { own.even.or(own.other) } else { own.other });
                    Bands { other: after.other.clone(), even: after.even.clone(), first }
                };
                headers = one(headers, &of(next).headers);
                footers = one(footers, &of(next).footers);
                is_mirrored |= after.usage == Usage::Mirrored;
                if usage == Usage::Left && after.usage == Usage::Mirrored {
                    // It says where its margins are, and those after it say where they are on right pages.
                    let margins = &mut page.margins;
                    (margins.left, margins.right) = (margins.right, margins.left);
                    section.page = page;
                }
            }
        }
        section.start = match layout.usage {
            _ if self.pages.made.is_empty() => SectionStart::Page,
            Usage::Left => SectionStart::EvenPage,
            Usage::Right => SectionStart::OddPage,
            _ => SectionStart::Page,
        };
        let is_left = next.is_some() && layout.usage == Usage::Left;
        let mut is_other = false;
        for bands in [&mut headers, &mut footers] {
            if takes_turns {
                break;
            }
            if next.is_none() && !is_first {
                bands.first = None;
            }
            // What the first page has if it is as all others: a left one may have its own.
            let usual =
                if is_left { bands.even.as_ref().or(bands.other.as_ref()) } else { bands.other.as_ref() };
            let (first, other) = (&bands.first, usual);
            // The same on the first page as on the others is no first page.
            let is_same = match (first, other) {
                (Some(first), Some(other)) => {
                    self.budget.work(first.weight.min(other.weight))?;
                    first.is(other) || (next.is_some() && first.blocks == other.blocks)
                }
                (None, None) => true,
                (None, Some(_)) => next.is_none(),
                (Some(_), None) => false,
            };
            is_other |= !is_same;
        }
        section.first_page_differs = is_other;
        if next.is_none() {
            for bands in [&mut headers, &mut footers] {
                bands.first = bands.first.take().or_else(|| bands.other.clone());
            }
        }
        self.pages.made.push(Made { section, headers, footers, is_mirrored });
        Ok(())
    }

    /// Puts the sections in the document: each has the headers of the one before that it does not say.
    pub(super) fn finish_pages(&mut self, out: &mut Vec<Block>) -> Result<(), Error> {
        if self.pages.made.is_empty() {
            self.turn(out, Turn::default())?;
        }
        if out.is_empty() && self.pages.made.len() == 1 {
            out.push(Block::Paragraph(self.sheet.empty_paragraph()));
        }
        self.end_section(out);
        let made = std::mem::take(&mut self.pages.made);
        let has_even = made.iter().any(|made| made.headers.even.is_some() || made.footers.even.is_some());
        let is_mirrored = made.first().is_some_and(|made| made.is_mirrored);
        self.document.even_pages_differ = has_even;
        self.document.mirrored_margins = is_mirrored;
        if made.iter().any(|made| made.is_mirrored != is_mirrored) {
            self.lose(What::Section, How::Approximated);
        }
        let mut before = [Bands::default(), Bands::default()];
        for made in made {
            let mut section = made.section;
            for (at, now) in [made.headers, made.footers].into_iter().enumerate() {
                let last = &mut before[at];
                let to = if at == 0 { &mut section.headers } else { &mut section.footers };
                let other = now.other.clone();
                to.other = self.band_beyond(&mut last.other, now.other)?;
                if section.first_page_differs {
                    to.first = self.band_beyond(&mut last.first, now.first)?;
                }
                if has_even {
                    to.even = self.band_beyond(&mut last.even, now.even.or(other))?;
                }
            }
            self.document.sections.push(section);
        }
        Ok(())
    }

    /// What a section says of a band, where the one before has `last`.
    fn band_beyond(
        &mut self,
        last: &mut Option<Band>,
        now: Option<Band>,
    ) -> Result<Option<Vec<Block>>, Error> {
        self.budget.work(now.as_ref().map_or(0, |now| now.weight))?;
        let is_same = match (&*last, &now) {
            // Each kind of pages has a copy of its own.
            (Some(last), Some(now)) => last.is(now) || last.blocks == now.blocks,
            (last, now) => last.is_none() && now.is_none(),
        };
        if is_same {
            return Ok(None);
        }
        let blocks = match &now {
            // A copy takes about as much more memory than its text in the file as there are tags in that.
            Some(band) => {
                self.budget.memory(band.weight.saturating_mul(24))?;
                band.blocks.to_vec()
            }
            None => Vec::new(),
        };
        *last = now;
        Ok(Some(blocks))
    }
}

fn layout(node: &Node<Of>) -> Layout {
    let usage = match node.get("page-usage") {
        Some("left") => Usage::Left,
        Some("right") => Usage::Right,
        Some("mirrored") => Usage::Mirrored,
        _ => Usage::All,
    };
    let mut layout = Layout { usage, ..Layout::default() };
    let area = |name: &str, side: &str| {
        let said = node.child(name).and_then(|style| style.child("header-footer-properties"));
        let length = |name: &str| said.and_then(|said| said.get_in(Of::Fo, name).and_then(units::length));
        let fixed = said.and_then(|said| said.get_in(Of::Svg, "height").and_then(units::length));
        Area {
            least: length("min-height").or(fixed).unwrap_or_default().max(Length::ZERO),
            gap: length(side).or(length("margin")).unwrap_or_default().max(Length::ZERO),
            is_dynamic: said.and_then(|said| said.get("dynamic-spacing")).is_some_and(units::is_true),
        }
    };
    layout.header = area("header-style", "margin-bottom");
    layout.footer = area("footer-style", "margin-top");
    let Some(said) = node.child("page-layout-properties") else { return layout };
    let length = |name: &str| said.get_in(Of::Fo, name).and_then(units::length);
    let page = &mut layout.page;
    page.width = length("page-width").filter(|width| *width > Length::ZERO).unwrap_or(page.width);
    page.height = length("page-height").filter(|height| *height > Length::ZERO).unwrap_or(page.height);
    let margin = |name: &str, padding: &str| {
        let margin = length(name).or(length("margin")).unwrap_or(USUAL_MARGIN);
        margin + length(padding).or(length("padding")).unwrap_or_default()
    };
    page.margins = Sides {
        top: margin("margin-top", "padding-top"),
        right: margin("margin-right", "padding-right"),
        bottom: margin("margin-bottom", "padding-bottom"),
        left: margin("margin-left", "padding-left"),
    };
    if let Some(said) = said.child("columns") {
        (layout.columns, layout.is_shifted) =
            columns(said, page.width - page.margins.left - page.margins.right);
    }
    layout.numbers = said.get("num-format").and_then(number_kind).unwrap_or_default();
    layout
}

/// Columns in text that is so wide, and whether the first has room at its left, which a document has not.
fn columns(said: &Node<Of>, width: Length) -> (Columns, bool) {
    let count = said.get_in(Of::Fo, "column-count").and_then(units::whole).unwrap_or(1).clamp(1, 100) as u16;
    let mut columns = Columns { count, ..Columns::default() };
    if count == 1 {
        return (columns, false);
    }
    let mut is_shifted = false;
    let length = |of: &Node<Of>, name: &str| of.get_in(Of::Fo, name).and_then(units::length);
    let line = said.child("column-sep");
    columns.line = line.is_some_and(|line| line.get("style") != Some("none") && line.get("width").is_some());
    let each: Vec<_> = said.children.iter().filter(|child| child.is(Of::Style, "column")).take(101).collect();
    let parts: Vec<i64> = each
        .iter()
        .map(|column| {
            let parts = column.get("rel-width").and_then(|text| text.trim().strip_suffix('*')?.parse().ok());
            parts.unwrap_or(0).clamp(0, 1 << 40)
        })
        .collect();
    let all: i64 = parts.iter().sum();
    let gap = length(said, "column-gap");
    if each.len() == usize::from(count) && all > 0 {
        let mut uneven = Vec::new();
        // Where they end, in whole twips but for the last: the parts are rounded.
        let (mut reached, mut last) = (0, Length::ZERO);
        for (i, (column, part)) in each.iter().zip(&parts).enumerate() {
            reached += part;
            let end_of_it = width.scaled(reached, all);
            let now =
                if i + 1 == each.len() { end_of_it } else { Length::twips(end_of_it.in_units(Unit::TWIP)) };
            let part = now - std::mem::replace(&mut last, now);
            let [start, end] =
                ["start-indent", "end-indent"].map(|name| length(column, name).unwrap_or_default());
            let after = each.get(i + 1).and_then(|next| length(next, "start-indent")).unwrap_or_default();
            let gap = if i + 1 == each.len() { Length::ZERO } else { end + after };
            uneven.push(Column { width: part - start - end, gap });
        }
        let widths = uneven.iter().map(|column| column.width);
        let (least, most) = (widths.clone().min().unwrap_or_default(), widths.max().unwrap_or_default());
        let gaps = || uneven[..uneven.len() - 1].iter().map(|column| column.gap);
        let start = length(each[0], "start-indent").unwrap_or_default();
        let end = each.last().and_then(|last| length(last, "end-indent")).unwrap_or_default();
        is_shifted = start != Length::ZERO;
        // Room at the right of the last one makes all of them less wide than they are by themselves.
        let is_whole = !is_shifted && end == Length::ZERO;
        let is_even = is_whole && most - least <= Length::points(1) && gaps().all(|gap| gap == uneven[0].gap);
        columns.gap = gap.unwrap_or(uneven[0].gap);
        if !is_even {
            columns.uneven = uneven;
        }
    } else {
        columns.gap = gap.unwrap_or_default();
    }
    (columns, is_shifted)
}
