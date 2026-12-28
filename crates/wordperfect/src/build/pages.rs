//! Pages: paper, margins, headers and footers, and the sections that these make of a text.

use std::rc::Rc;

use docmeleon_core::{Budget, Error, How, Length, What};
use docmeleon_text::*;

use super::state::{HALF_INCH, UNIT, length, without_usual};
use super::story::{self, Columns as Defined, Edges};

/// Letter, in 1/1200 inch: the paper if a file says none.
const LETTER: [i32; 2] = [10_200, 13_200];
/// The room between a header or a footer and the text, and the height of a line with only a page number.
const APART: i32 = 200;

/// A header or a footer.
#[derive(Clone, Debug)]
pub(crate) struct Band {
    /// 1 on all pages, 2 on odd ones, 4 on even ones.
    pub(crate) pages: u8,
    pub(crate) height: i32,
    pub(crate) blocks: Rc<Vec<Block>>,
    /// About how much memory a copy takes.
    pub(crate) weight: usize,
}

impl Band {
    pub(crate) fn new(pages: u8, height: i32, blocks: Vec<Block>) -> Band {
        Band { pages, height, weight: weight(&blocks), blocks: Rc::new(blocks) }
    }
}

/// About how much memory blocks take.
fn weight(blocks: &[Block]) -> usize {
    let of_inline = |inline: &Inline| match &inline.kind {
        InlineKind::Text(text) => size_of::<Inline>() + text.len(),
        _ => size_of::<Inline>(),
    };
    let of_cell = |cell: &Cell| size_of::<Cell>() + weight(&cell.blocks);
    let of_block = |block: &Block| match block {
        Block::Paragraph(p) => {
            let tabs = p.props.tabs.as_ref().map_or(0, |tabs| tabs.len() * size_of::<TabStop>());
            tabs + p.typed_label().iter().chain(&p.inlines).map(of_inline).sum::<usize>()
        }
        Block::Table(table) => {
            table.rows.iter().map(|row| size_of::<Row>() + row.cells.iter().map(of_cell).sum::<usize>()).sum()
        }
    };
    blocks.iter().map(|block| size_of::<Block>() + of_block(block)).sum()
}

impl PartialEq for Band {
    fn eq(&self, other: &Band) -> bool {
        self.pages == other.pages && self.height == other.height && Rc::ptr_eq(&self.blocks, &other.blocks)
    }
}

/// What holds for pages.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Layout {
    /// How wide and how high the paper is.
    pub(crate) paper: [i32; 2],
    pub(crate) top: i32,
    pub(crate) bottom: i32,
    /// Header A and B, footer A and B.
    pub(crate) bands: [Option<Band>; 4],
    /// Where the page number stands: 0 nowhere, 1 to 4 above, 5 to 8 below; and what stands around it.
    pub(crate) number: u8,
    pub(crate) number_style: Rc<Vec<Inline>>,
    pub(crate) columns: Option<Rc<Defined>>,
    /// What only WordPerfect 6 and later have: how the numbers of pages are written, where the text stands on the page, and the
    /// room between headers and footers and the text.
    pub(crate) numbers: NumberKind,
    pub(crate) align: VerticalAlign,
    pub(crate) apart: [i32; 2],
}

/// Bits of the code that keeps something from a page.
const NO_NUMBER: u8 = 1;
const NUMBER_BELOW: u8 = 2;

/// A section, all but its text.
#[derive(Clone, Debug)]
struct Head {
    start: SectionStart,
    layout: Layout,
    /// What its first page has, if that differs, and what is kept from it.
    first: Option<(Layout, u8)>,
    first_page: Option<u32>,
}

pub(crate) struct Pages {
    /// What the codes said so far.
    pub(crate) next: Layout,
    /// What is kept from the page that starts.
    pub(crate) kept_away: u8,
    /// The number of the page that starts.
    pub(crate) number: Option<u32>,
    /// Whether the page that starts has an odd number.
    pub(crate) is_odd: Option<bool>,
    /// The section that the text is in.
    now: Head,
    done: Vec<(Head, Vec<Block>)>,
    /// Nothing is on this page yet.
    is_fresh: bool,
    has_break: bool,
    /// The section is on its first page.
    is_first: bool,
}

/// What a paragraph or a table does with the page that it starts on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Start {
    Here,
    /// It has to say itself that it starts a page.
    NewPage,
}

impl Pages {
    pub(crate) fn new() -> Pages {
        let next = Layout {
            paper: LETTER,
            top: 1200,
            bottom: 1200,
            bands: [None, None, None, None],
            number: 0,
            number_style: Rc::new(vec![number()]),
            columns: None,
            numbers: NumberKind::Decimal,
            align: VerticalAlign::Top,
            apart: [APART; 2],
        };
        let now = Head { start: SectionStart::Page, layout: next.clone(), first: None, first_page: None };
        Pages {
            next,
            kept_away: 0,
            number: None,
            is_odd: None,
            now,
            done: Vec::new(),
            is_fresh: true,
            has_break: false,
            is_first: true,
        }
    }

    pub(crate) fn is_fresh(&self) -> bool {
        self.is_fresh
    }

    /// Margins as places from the left edge of the paper that the next text is on.
    pub(crate) fn edges(&self, margins: [i32; 2]) -> Edges {
        if self.is_fresh { &self.next } else { &self.now.layout }.edges(margins)
    }

    /// The next text is on a new page.
    pub(crate) fn break_page(&mut self) {
        (self.has_break, self.is_fresh) = (true, true);
    }

    /// The text goes on to a next page of itself.
    pub(crate) fn flow(&mut self) {
        self.is_first = false;
    }

    /// Something starts, after these blocks of the section. A section takes them if a new one has to start here.
    pub(crate) fn start(
        &mut self,
        blocks: &mut Vec<Block>,
        can_say: bool,
        budget: &mut Budget,
    ) -> Result<Start, Error> {
        let (is_fresh, has_break) = (self.is_fresh, self.has_break);
        (self.is_fresh, self.has_break) = (false, false);
        let number = self.number.take();
        if !is_fresh {
            // Other paper has to wait for a page that starts here.
            let now = &mut self.now;
            let next = Layout { paper: now.layout.paper, ..self.next.clone() };
            let is_same = next == now.layout;
            if is_same && number.is_none() {
                return Ok(Start::Here);
            }
            let text = |layout: &Layout| [layout.top + layout.room(false), layout.bottom + layout.room(true)];
            let edge = |layout: &Layout| [layout.top, layout.bottom];
            let is_same_side =
                |i: usize| text(&next)[i] == text(&now.layout)[i] || edge(&next)[i] == edge(&now.layout)[i];
            let only_bands = next.columns == now.layout.columns && is_same_side(0) && is_same_side(1);
            // Only once: else the page may well be another, of which nothing is said.
            if self.is_first && only_bands && (is_same || now.first.is_none()) {
                // The number is that of this page. Headers and footers hold from the next page on.
                now.first_page = number.or(now.first_page);
                if !is_same {
                    let was = std::mem::replace(&mut now.layout, next);
                    now.first.get_or_insert((was, 0));
                }
                return Ok(Start::Here);
            }
            self.cut(SectionStart::Continuous, next, blocks, budget)?;
            self.now.first_page = number;
            return Ok(Start::Here);
        }
        let is_odd = self.is_odd.take();
        let kept_away = Some(std::mem::take(&mut self.kept_away)).filter(|&away| self.next.has(away));
        let needs =
            self.next != self.now.layout || number.is_some() || is_odd.is_some() || kept_away.is_some();
        if !needs && (can_say || !has_break) {
            self.is_first &= !has_break;
            return Ok(if has_break { Start::NewPage } else { Start::Here });
        }
        let start = match is_odd {
            Some(true) => SectionStart::OddPage,
            Some(false) => SectionStart::EvenPage,
            None => SectionStart::Page,
        };
        self.cut(start, self.next.clone(), blocks, budget)?;
        self.now.first_page = number;
        self.now.first = kept_away.map(|away| (self.next.clone(), away));
        Ok(Start::Here)
    }

    /// Starts a section, in place of the one there is if that has no text.
    fn cut(
        &mut self,
        start: SectionStart,
        layout: Layout,
        blocks: &mut Vec<Block>,
        budget: &mut Budget,
    ) -> Result<(), Error> {
        budget.memory(size_of::<(Head, Section)>())?;
        let is_new = !blocks.is_empty();
        let start = if is_new || start != SectionStart::Continuous { start } else { self.now.start };
        let head = Head { start, layout, first: None, first_page: None };
        let was = std::mem::replace(&mut self.now, head);
        if is_new {
            self.done.push((was, std::mem::take(blocks)));
        }
        self.is_first |= start != SectionStart::Continuous;
        Ok(())
    }

    /// The sections, with the text of the last one, and whether even pages have headers and footers of their own.
    pub(crate) fn end(
        mut self,
        blocks: Vec<Block>,
        margins: [i32; 2],
        document: &mut Document,
        budget: &mut Budget,
        lose: &mut dyn FnMut(What, How),
    ) -> Result<(Vec<Section>, bool), Error> {
        if self.next.bands != self.now.layout.bands || self.next.number != self.now.layout.number {
            // There is no page any more that they would be on.
            lose(What::Header, How::Dropped);
        }
        if self.next.paper != self.now.layout.paper {
            lose(What::Section, How::Dropped);
        }
        if self.done.is_empty() || !blocks.is_empty() {
            self.done.push((self.now, blocks));
        }
        let even_differs = self.done.iter().any(|(head, _)| {
            let first = head.first.as_ref().map(|first| &first.0);
            [Some(&head.layout), first].into_iter().flatten().any(Layout::has_even)
        });
        let mut sections: Vec<Section> = Vec::with_capacity(self.done.len());
        let mut last = [const { Vec::new() }; 6];
        for (head, blocks) in self.done {
            let mut section = head.layout.section(margins);
            // Headers, footers and notes are between the margins, and a page may have columns that reach further, or less far.
            let edges = head.layout.edges(margins);
            let right = length(head.layout.paper[0] - edges[1]).max(Length::ZERO);
            let page = section.page.margins;
            let moves = Moves {
                left: length(edges[0]) - page.left,
                right: right - page.right,
                width: section.page.width - page.left - page.right,
            };
            (section.start, section.first_page, section.blocks) = (head.start, head.first_page, blocks);
            section.first_page_differs = head.first.is_some();
            if let Some((first, _)) = &head.first {
                // Where there is a header only on the first page, that says how far it is from the edge.
                let page = &mut section.page;
                if head.layout.room(false) == 0 && first.room(false) > 0 {
                    page.header = length(first.top);
                }
                if head.layout.room(true) == 0 && first.room(true) > 0 {
                    page.footer = length(first.bottom);
                }
            }
            let mut all = [const { Vec::new() }; 6];
            for is_footer in [false, true] {
                let at = 3 * usize::from(is_footer);
                all[at] = head.layout.band(is_footer, false, 0, budget)?;
                if even_differs {
                    all[at + 1] = head.layout.band(is_footer, true, 0, budget)?;
                }
                if let Some((first, kept_away)) = &head.first {
                    // Most first pages have an odd number.
                    all[at + 2] = first.band(is_footer, false, *kept_away, budget)?;
                }
            }
            for blocks in &mut all {
                moves.blocks(blocks, &document.default_paras);
            }
            let mut ids = Vec::new();
            all.iter().chain([&section.blocks]).for_each(|blocks| note_ids(blocks, &mut ids));
            for id in ids {
                if let Some(note) = document.notes.get_mut(id.0 as usize) {
                    moves.blocks(&mut note.blocks, &document.default_paras);
                }
            }
            // What the first page goes without may be something that no page shows.
            section.first_page_differs &= all[2] != all[0] || all[5] != all[3];
            for (i, blocks) in all.iter().enumerate() {
                if i % 3 == 2 && !section.first_page_differs || *blocks == last[i] {
                    continue;
                }
                budget.memory(blocks.len().max(1) * size_of::<Block>())?;
                let bands = if i < 3 { &mut section.headers } else { &mut section.footers };
                let place = [&mut bands.other, &mut bands.even, &mut bands.first];
                let mut blocks = blocks.clone();
                if blocks.is_empty() {
                    blocks.push(Block::Paragraph(Paragraph::default()));
                }
                *place.into_iter().nth(i % 3).expect("one of three") = Some(blocks);
            }
            for (i, blocks) in all.into_iter().enumerate() {
                if i % 3 < 2 || section.first_page_differs {
                    last[i] = blocks;
                }
            }
            sections.push(section);
        }
        // Notes that nothing in the text belongs to stay where they are.
        let nowhere = Moves { left: Length::ZERO, right: Length::ZERO, width: length(0xffff) };
        for note in &mut document.notes {
            nowhere.blocks(&mut note.blocks, &document.default_paras);
        }
        Ok((sections, even_differs))
    }
}

/// The number of the page.
pub(crate) fn number() -> Inline {
    Inline::new(InlineKind::Field(Field { kind: FieldKind::PageNumber, result: Vec::new() }))
}

/// How many letters have which margins.
#[derive(Default)]
pub(crate) struct MarginCounts(Vec<([i32; 2], usize)>);

impl MarginCounts {
    pub(crate) fn add(&mut self, margins: [i32; 2], letters: usize) {
        if let Some(known) = self.0.iter_mut().find(|known| known.0 == margins) {
            known.1 += letters;
        } else if self.0.len() < 256 {
            // A text has not more than some; with very many of them the first ones do.
            self.0.push((margins, letters));
        }
    }

    /// Those that most letters have, and of some with as many the first.
    pub(crate) fn most(&self) -> Option<[i32; 2]> {
        self.0.iter().rev().max_by_key(|count| count.1).map(|count| count.0)
    }
}

/// How much further in, at the left and at the right, a text was that is now between other edges.
struct Moves {
    left: Length,
    right: Length,
    /// How wide the text is now.
    width: Length,
}

impl Moves {
    fn blocks(&self, blocks: &mut [Block], default: &ParaProps) {
        for block in blocks {
            let p = match block {
                Block::Paragraph(p) => p,
                Block::Table(table) => {
                    story::move_table(table, self.left);
                    continue;
                }
            };
            for (side, by) in [(&mut p.props.left, self.left), (&mut p.props.right, self.right)] {
                if by != Length::ZERO {
                    *side = Some(side.unwrap_or_default() + by);
                }
            }
            let Some(tabs) = &mut p.props.tabs else { continue };
            tabs.iter_mut().for_each(|tab| tab.position = tab.position + self.left);
            // Beyond the text only those that some text goes to.
            let is_of_use = |tab: &TabStop| tab.kind != TabKind::Left || tab.leader != TabLeader::None;
            tabs.retain(|tab| tab.position > Length::ZERO && (tab.position <= self.width || is_of_use(tab)));
            let left = p.props.left.or(default.left).unwrap_or_default();
            let start = left + p.props.first_line.or(default.first_line).unwrap_or_default();
            let Some(tabs) = &mut p.props.tabs else { continue };
            // A tab after a label is as one in the text.
            let label = p.label.as_ref().map_or(&[][..], |label| &label.inlines);
            let label = story::needed(tabs, [start, left], label);
            let kept = label.max(story::needed(tabs, [start, left], &p.inlines));
            without_usual(tabs, kept);
            if p.props.tabs == default.tabs {
                p.props.tabs = None;
            }
        }
    }
}

/// The notes in a text.
fn note_ids(blocks: &[Block], out: &mut Vec<NoteId>) {
    for block in blocks {
        match block {
            Block::Paragraph(p) => out.extend(p.inlines.iter().filter_map(|inline| match inline.kind {
                InlineKind::Note(id) => Some(id),
                _ => None,
            })),
            Block::Table(table) => {
                table.rows.iter().flat_map(|row| &row.cells).for_each(|cell| note_ids(&cell.blocks, out));
            }
        }
    }
}

/// Columns whose widths differ by no more than this are as wide.
const NEARLY: i32 = 12;

impl Layout {
    /// Whether an even page has something else above or below than an odd one.
    fn has_even(&self) -> bool {
        matches!(self.number, 4 | 8) || self.bands.iter().flatten().any(|band| band.pages & 1 == 0)
    }

    /// Whether there is any of what is kept from a page.
    fn has(&self, kept_away: u8) -> bool {
        self.number != 0 && kept_away & (NO_NUMBER | NUMBER_BELOW) != 0
            || self.bands.iter().enumerate().any(|(i, band)| band.is_some() && kept_away & 4 << i != 0)
    }

    /// The bands that show on odd or even pages.
    fn shown(&self, is_footer: bool, is_even: bool, kept_away: u8) -> impl Iterator<Item = &Band> {
        let on = if is_even { 5 } else { 3 };
        let from = 2 * usize::from(is_footer);
        let bands = self.bands.iter().enumerate().skip(from).take(2);
        bands
            .filter(move |(i, _)| kept_away & 4 << i == 0)
            .filter_map(|(_, band)| band.as_ref())
            .filter(move |band| band.pages & on != 0)
    }

    /// What is above or below the text.
    fn band(
        &self,
        is_footer: bool,
        is_even: bool,
        kept_away: u8,
        budget: &mut Budget,
    ) -> Result<Vec<Block>, Error> {
        let mut all = Vec::new();
        for band in self.shown(is_footer, is_even, kept_away) {
            budget.memory(band.weight)?;
            all.extend(band.blocks.iter().cloned());
        }
        let number = match self.number {
            number if kept_away & NUMBER_BELOW != 0 && number != 0 => 6,
            _ if kept_away & NO_NUMBER != 0 => 0,
            number => number,
        };
        if number != 0 && is_footer == (number > 4) {
            let alignment = match (number - 1) % 4 {
                0 => Alignment::Left,
                1 => Alignment::Center,
                2 => Alignment::Right,
                _ if is_even => Alignment::Left,
                _ => Alignment::Right,
            };
            let props = ParaProps { alignment: Some(alignment), ..ParaProps::default() };
            let inlines = (*self.number_style).clone();
            budget.memory(size_of::<Block>() + inlines.len() * size_of::<Inline>())?;
            let paragraph = Block::Paragraph(Paragraph { props, inlines, ..Paragraph::default() });
            // Below other footers, and above other headers.
            all.insert(if is_footer { all.len() } else { 0 }, paragraph);
        }
        Ok(all)
    }

    /// How much room the headers or the footers take.
    fn room(&self, is_footer: bool) -> i32 {
        let heights = [false, true].into_iter().flat_map(|is_even| self.shown(is_footer, is_even, 0));
        let band = heights.map(|band| band.height).max();
        let number = (self.number != 0 && is_footer == (self.number > 4)).then_some(APART);
        band.max(number).map_or(0, |height| height + self.apart[usize::from(is_footer)])
    }

    /// Margins as places from the left edge of the paper.
    fn edges(&self, margins: [i32; 2]) -> Edges {
        let right = self.paper[0] - margins[1];
        [margins[0], if right > margins[0] { right } else { margins[0] + HALF_INCH }]
    }

    /// A section with these pages, whose text is between these margins.
    fn section(&self, margins: [i32; 2]) -> Section {
        let ([width, height], edges) = (self.paper, self.edges(margins));
        let (edges, columns) = match &self.columns {
            Some(columns) if columns.edges.len() > 1 => {
                let all = &columns.edges;
                let ends = [all[0][0], all[all.len() - 1][1]];
                let next = all[1..].iter().map(|next| next[0]);
                let gaps = all.iter().zip(next).map(|(column, next)| (next - column[1]).max(0));
                // The last one has none after it.
                let each: Vec<[i32; 2]> = all
                    .iter()
                    .zip(gaps.chain([0]))
                    .map(|(column, gap)| [(column[1] - column[0]).max(1), gap])
                    .collect();
                let is_like = |a: i32, b: i32| (a - b).abs() <= NEARLY;
                let is_even = each.iter().all(|column| is_like(column[0], each[0][0]))
                    && each[..each.len() - 1].iter().all(|column| is_like(column[1], each[0][1]));
                let column = |&[width, gap]: &[i32; 2]| Column { width: length(width), gap: length(gap) };
                let uneven = if is_even { Vec::new() } else { each.iter().map(column).collect() };
                // Columns that have widths of their own may leave room at the right.
                let has_room = !is_even && ends[0] == edges[0] && ends[1] < edges[1];
                (
                    if has_room { edges } else { ends },
                    Columns {
                        count: all.len() as u16,
                        gap: length(each[0][1]),
                        uneven,
                        ..Columns::default()
                    },
                )
            }
            _ => (edges, Columns::default()),
        };
        Section {
            page: Page {
                width: length(width),
                height: length(height),
                margins: Sides {
                    top: length(self.top + self.room(false)),
                    right: length((width - edges[1]).max(0)),
                    bottom: length(self.bottom + self.room(true)),
                    left: length(edges[0]),
                },
                gutter: Length::ZERO,
                header: length(self.top),
                footer: length(self.bottom),
            },
            columns,
            align: self.align,
            page_numbers: self.numbers,
            ..Section::default()
        }
    }
}

/// About how high blocks are, with lines that are not broken.
pub(crate) fn height(blocks: &[Block], document: &Document) -> i32 {
    let default = &document.default_paras;
    height_of(blocks, &|p, _| {
        let inlines = p.typed_label().iter().chain(&p.inlines);
        let sizes = inlines.map(|inline| inline.props.size).chain([p.mark.size]);
        let size = sizes.map(|size| size.or(document.default_chars.size)).max().flatten();
        let spacing = p.props.line_spacing.or(default.line_spacing);
        let below = p.props.below.or(default.below);
        (size.unwrap_or_default(), spacing.unwrap_or_default(), below.unwrap_or_default())
    })
}

/// How large the letters of a paragraph are, how high its lines, and how much room is below it if this comes after it.
type Look<'a> = dyn Fn(&Paragraph, Option<&Block>) -> (Length, LineSpacing, Length) + 'a;

/// The same, for paragraphs that look like this.
pub(crate) fn height_of(blocks: &[Block], look: &Look<'_>) -> i32 {
    let of_block = |(i, block): (usize, &Block)| match block {
        Block::Paragraph(p) => {
            let (size, spacing, below) = look(p, blocks.get(i + 1));
            let line = size.scaled(7, 6);
            let line = match spacing {
                LineSpacing::Multiple(lines) => line.scaled(lines.in_parts(256).into(), 256),
                LineSpacing::AtLeast(least) => line.max(least),
                LineSpacing::Exactly(exactly) => exactly,
            };
            (line + below).in_units(UNIT).clamp(0, 0xffff) as i32
        }
        Block::Table(table) => {
            let of_row = |row: &Row| row.cells.iter().map(|cell| height_of(&cell.blocks, look)).max();
            table.rows.iter().filter_map(of_row).fold(0, i32::saturating_add)
        }
    };
    blocks.iter().enumerate().map(of_block).fold(0, i32::saturating_add)
}

/// Whether a header is only there to have none.
pub(crate) fn is_blank(blocks: &[Block]) -> bool {
    match blocks {
        [] => true,
        [Block::Paragraph(p)] => {
            // A line below it is something to see.
            p.is_empty() && p.props.borders.is_none_or(|borders| borders == Borders::default())
        }
        _ => false,
    }
}
