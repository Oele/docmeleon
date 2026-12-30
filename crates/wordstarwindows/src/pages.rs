//! From pages with frames to sections with text.

use std::mem;

use docmeleon_core::{Error, How, Length, What};
use docmeleon_text::{Bands, Block, Columns, NumberKind, Page, Paragraph, Section, SectionStart, Sides};

use crate::frames::{Kind, Sheetful};
use crate::read::Reader;
use crate::story::{Piece, Room};
use crate::styles::length;

/// A page that is smaller than this is none.
const SMALLEST: Length = Length::points(36);

/// The paper of a page and how its text stands on it.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Layout {
    page: Page,
    columns: Columns,
}

/// The header and the footer of a page.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Edge {
    header: Option<Vec<Block>>,
    footer: Option<Vec<Block>>,
}

/// What is known of a page before its text.
struct Start {
    layout: Layout,
    edge: Edge,
    number: Option<u32>,
    kind: Option<NumberKind>,
}

/// How a page begins.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Begin {
    /// With a new text.
    Text,
    /// Where the text has a code for a new page, or where there is no more text.
    Break,
    /// With a paragraph.
    Paragraph,
    /// Within one.
    Within,
}

/// Pages that make a section.
struct Part {
    layout: Layout,
    kind: Option<NumberKind>,
    /// The number of its first page, and that of its last one so far.
    first: u32,
    last: u32,
    /// The headers and footers of its first page, and of the others with an odd and with an even number.
    edges: [Option<Edge>; 3],
    blocks: Vec<Block>,
    /// It only begins because a table begins a page.
    goes_on: bool,
}

/// The sections as far as they are made.
#[derive(Default)]
pub(crate) struct Parts {
    parts: Vec<Part>,
    /// What comes next is on a new page.
    is_on_new_page: bool,
}

impl Part {
    fn new(start: Start, last: Option<u32>) -> Part {
        let first = start.number.unwrap_or(last.map_or(1, |last| last.saturating_add(1)));
        Part {
            layout: start.layout,
            kind: start.kind,
            first,
            last: first,
            edges: [Some(start.edge), None, None],
            blocks: Vec::new(),
            goes_on: false,
        }
    }

    /// Which of its headers the next page has.
    fn slot(&self) -> usize {
        if self.last.saturating_add(1) % 2 == 1 { 1 } else { 2 }
    }

    /// Whether the next page looks as this section has it, but for its headers.
    fn has_place_for(&self, start: &Start) -> bool {
        let is_next = start.number.is_none_or(|number| number == self.last.saturating_add(1));
        let is_same_kind = start.kind.is_none() || self.kind.is_none() || start.kind == self.kind;
        is_next && is_same_kind && start.layout == self.layout
    }

    fn has_edge_for(&self, start: &Start) -> bool {
        self.edges[self.slot()].as_ref().is_none_or(|edge| *edge == start.edge)
    }

    fn add(&mut self, start: Start) {
        self.kind = self.kind.or(start.kind);
        let slot = self.slot();
        self.edges[slot].get_or_insert(start.edge);
        self.last = self.last.saturating_add(1);
    }

    /// The headers of all its pages: the first, the odd ones and the even ones.
    fn all_edges(&mut self) -> [Edge; 3] {
        let [first, odd, even] = mem::take(&mut self.edges);
        let first = first.unwrap_or_default();
        let odd = odd.or_else(|| even.clone()).unwrap_or_else(|| first.clone());
        let even = even.unwrap_or_else(|| odd.clone());
        [first, odd, even]
    }
}

impl Parts {
    fn push(&mut self, blocks: impl IntoIterator<Item = Block>) {
        for mut block in blocks {
            if mem::take(&mut self.is_on_new_page) {
                match &mut block {
                    Block::Paragraph(own) => own.props.page_break_before = Some(true),
                    Block::Table(_) => self.go_on(),
                }
            }
            if let Some(part) = self.parts.last_mut() {
                part.blocks.push(block);
            }
        }
    }

    /// Begins a section like the last one.
    fn go_on(&mut self) {
        if let Some(Part { layout, kind, last, .. }) = self.parts.last() {
            let (layout, kind, last) = (layout.clone(), *kind, *last);
            let edges = Default::default();
            self.parts.push(Part {
                layout,
                kind,
                first: last,
                last,
                edges,
                blocks: Vec::new(),
                goes_on: true,
            });
        }
    }

    /// What comes next is on a new page. A page with nothing on it gets a paragraph, or it would not be there.
    fn new_page(&mut self) {
        if self.is_on_new_page || self.parts.last().is_some_and(|part| part.blocks.is_empty()) {
            self.push([Block::Paragraph(Paragraph::default())]);
        }
        self.is_on_new_page = true;
    }
}

impl Reader<'_> {
    /// All pages with what is on them.
    pub(crate) fn pages(&mut self, pages: &[Sheetful]) -> Result<Parts, Error> {
        let mut parts = Parts::default();
        // Pages with the same text come after each other.
        for pages in pages.chunk_by(|a, b| a.frames[0].group == b.frames[0].group) {
            let group = pages[0].frames[0].group;
            let text = if self.told.insert(group) { self.text_of(group)? } else { Vec::new() };
            let mut story =
                self.story(&text, Room { is_of_pages: true, ..Room::default() })?.into_iter().peekable();
            let is_bare = story.len() == 1 && story.peek().is_some_and(|piece| piece.paragraph.is_empty());
            let mut below: Vec<Block> = Vec::new();
            for (at, page) in pages.iter().enumerate() {
                let from = page.frames[0].start;
                // The text of the page before, and then what stands low on it.
                while at > 0
                    && let Some(piece) = story.next_if(|piece| piece.start < from)
                {
                    push_piece(&mut parts, piece);
                }
                parts.push(mem::take(&mut below));
                let begin = match story.peek() {
                    _ if at == 0 => Begin::Text,
                    None => Begin::Break,
                    Some(piece) if piece.start == from && piece.is_on_new_page => Begin::Break,
                    Some(piece) if piece.start == from => Begin::Paragraph,
                    _ => Begin::Within,
                };
                let (above, lower) = self.begin_page(page, begin, &mut parts)?;
                if let Some(piece) = story.peek_mut().filter(|_| begin != Begin::Within) {
                    // That is said already.
                    piece.is_on_new_page = false;
                }
                let has_frames = !above.is_empty() || !lower.is_empty();
                parts.push(above);
                below = lower;
                if is_bare && at == 0 && has_frames {
                    // All that is on the page is in frames.
                    story.next();
                }
            }
            for piece in story {
                push_piece(&mut parts, piece);
            }
            parts.push(below);
        }
        if parts.is_on_new_page {
            parts.push([Block::Paragraph(Paragraph::default())]);
        }
        Ok(parts)
    }

    /// Finds the section for a page, and reads what stands on it beside its text: that of its upper half and of its lower one.
    fn begin_page(
        &mut self,
        page: &Sheetful,
        begin: Begin,
        parts: &mut Parts,
    ) -> Result<(Vec<Block>, Vec<Block>), Error> {
        let start = self.start_of(page)?;
        self.budget.memory(size_of::<Part>())?;
        let last = parts.parts.last_mut();
        let number = last.as_ref().map(|last| last.last);
        match last.filter(|_| begin != Begin::Text) {
            Some(last) if last.has_place_for(&start) && last.has_edge_for(&start) => {
                last.add(start);
                if begin == Begin::Break {
                    parts.new_page();
                }
            }
            Some(last) if begin == Begin::Within => {
                // A section cannot begin within a paragraph.
                if !last.has_place_for(&start) {
                    self.lose(What::Section, How::Approximated);
                }
                if !last.has_edge_for(&start) {
                    self.lose(What::Header, How::Approximated);
                }
                last.add(start);
            }
            _ => {
                if parts.is_on_new_page {
                    parts.push([Block::Paragraph(Paragraph::default())]);
                }
                parts.parts.push(Part::new(start, number));
            }
        }
        let (above, below) = page.beside();
        let edge = self.left_edge;
        let mut blocks = [Vec::new(), Vec::new()];
        for (frames, blocks) in [above, below].into_iter().zip(&mut blocks) {
            for at in frames {
                blocks.extend(self.frame(page, at, edge, 1)?);
            }
        }
        // In a damaged file frames can be in each other in a circle.
        for (at, frame) in page.frames.iter().enumerate().skip(1) {
            if matches!(frame.kind, Kind::Beside | Kind::Above | Kind::Below) {
                blocks[1].extend(self.frame(page, at, edge, 1)?);
            }
        }
        let [above, below] = blocks;
        Ok((above, below))
    }

    /// The paper of a page, its margins and columns, and its header and footer.
    fn start_of(&mut self, page: &Sheetful) -> Result<Start, Error> {
        let own = &page.frames[0];
        let style = self.sheet.frame(own.style);
        if style.is_none() {
            self.lose(What::Section, How::Dropped);
        }
        let style = style.unwrap_or_default();
        if style.is_drawn {
            // Lines around the text, or a colour behind it.
            self.lose(What::Section, How::Approximated);
        }
        // Its edges are the places of the first and the last dot.
        let [width, height] = [own.edges[2], own.edges[3]].map(|edge| length(edge.saturating_add(1)));
        let mut paper = Page { margins: style.margins, ..Page::default() };
        if width >= SMALLEST && height >= SMALLEST {
            (paper.width, paper.height) = (width, height);
        }
        self.left_edge = style.margins.left;
        (self.right_edge, self.paper_width) = (style.margins.right, paper.width);
        let mut columns = Columns { count: style.columns, ..Columns::default() };
        if style.columns > 1 {
            columns.gap = style.gap;
        }
        self.page_numbers = None;
        let mut edge = Edge::default();
        for (at, frame) in page.frames.iter().enumerate() {
            let band = match frame.kind {
                Kind::Header => &mut edge.header,
                Kind::Footer => &mut edge.footer,
                _ => continue,
            };
            let blocks = self.frame(page, at, style.margins.left, 1)?;
            band.get_or_insert_default().extend(blocks);
            let margins = self.sheet.frame(frame.style).unwrap_or_default().margins;
            if frame.kind == Kind::Header {
                paper.header = length(frame.edges[1]) + margins.top;
            } else {
                paper.footer = (paper.height - length(frame.edges[3]) + margins.bottom).max(Length::ZERO);
            }
        }
        // One without anything in it is none.
        for band in [&mut edge.header, &mut edge.footer] {
            band.take_if(|blocks| blocks.is_empty());
        }
        let number = Some(u32::from(own.number)).filter(|number| (1..0xffff).contains(number));
        let layout = Layout { page: paper, columns };
        Ok(Start { layout, edge, number, kind: self.page_numbers.take() })
    }

    /// The sections of the document.
    pub(crate) fn sections(&mut self, parts: Parts) -> Result<(), Error> {
        let mut last: Option<u32> = None;
        // Whether an earlier section has one: then one without has to say so.
        let (mut has_header, mut has_footer) = (false, false);
        let mut all = Vec::new();
        for mut part in parts.parts {
            let edges = if part.goes_on { None } else { Some(part.all_edges()) };
            self.document.even_pages_differ |= edges.as_ref().is_some_and(|[_, odd, even]| odd != even);
            all.push((part, edges));
        }
        let has_even = self.document.even_pages_differ;
        for (at, (part, edges)) in all.into_iter().enumerate() {
            self.budget.memory(size_of::<Section>())?;
            let is_next = last.map_or(part.first == 1, |last| last.saturating_add(1) == part.first);
            last = Some(part.last);
            let mut section = Section {
                start: if at == 0 { SectionStart::default() } else { SectionStart::Page },
                page: part.layout.page,
                columns: part.layout.columns,
                first_page: (!is_next && !part.goes_on).then_some(part.first),
                page_numbers: part.kind.unwrap_or_default(),
                blocks: part.blocks,
                ..Section::default()
            };
            if let Some([first, odd, even]) = edges {
                let differs = first != if part.first % 2 == 1 { odd.clone() } else { even.clone() };
                has_header |= [&first, &odd, &even].iter().any(|edge| edge.header.is_some());
                has_footer |= [&first, &odd, &even].iter().any(|edge| edge.footer.is_some());
                section.first_page_differs = differs;
                let said = |band: Option<Vec<Block>>, has: bool| band.or_else(|| has.then(Vec::new));
                let bands = |other, first, even, has| Bands {
                    other: said(other, has),
                    first: if differs { said(first, has) } else { None },
                    even: if has_even { said(even, has) } else { None },
                };
                section.headers = bands(odd.header, first.header, even.header, has_header);
                section.footers = bands(odd.footer, first.footer, even.footer, has_footer);
            }
            self.document.sections.push(section);
        }
        if self.document.sections.is_empty() {
            self.document.sections.push(Section {
                page: Page { margins: Sides::default(), ..Page::default() },
                ..Section::default()
            });
        }
        Ok(())
    }
}

fn push_piece(parts: &mut Parts, piece: Piece) {
    if piece.is_on_new_page {
        parts.new_page();
    }
    parts.push([Block::Paragraph(piece.paragraph)]);
}
