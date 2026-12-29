//! Layouts of pages: paper, margins, columns, headers and footers.

use docmeleon_core::{Error, How, Length, What};
use docmeleon_text::{
    Bands, Block, Column, Columns, NumberKind, Page, Paragraph, Section, SectionStart, Sides, TabStop,
};

use crate::codes::number;
use crate::file::{Node, Parts};
use crate::read::{Flow, Of, Reader};
use crate::styles;

/// Bits of a layout.
const ALL_PAGES: i64 = 0x200;
const MIRRORED: i64 = 0x400;
const HEADER_LATER: i64 = 0x800;
const FOOTER_LATER: i64 = 0x1000;
/// Bits of a page.
const LINE_BETWEEN: i64 = 2;
const LINES_AROUND: i64 = 4;

/// The headers and the footers, each of the right pages and then of the left ones.
const BANDS: [[&[u8]; 2]; 2] = [[b"hrght", b"hlft"], [b"frght", b"flft"]];

/// A layout.
#[derive(Clone, Copy)]
pub(crate) struct Layout<'a> {
    pub(crate) name: &'a [u8],
    flags: i64,
    right: Option<&'a Node<'a>>,
    left: Option<&'a Node<'a>>,
    /// The sections that each header and footer has.
    bands: [[&'a [Node<'a>]; 2]; 2],
}

/// The numbers of pages that a header or a footer shows.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Numbers {
    pub(crate) kind: Option<NumberKind>,
    /// The number that a page has, and which page.
    pub(crate) start: Option<(u32, u32)>,
}

/// The layouts of a file.
pub(crate) fn layouts<'a>(parts: &'a Parts<'a>) -> Vec<Layout<'a>> {
    let of = |node: &'a Node<'a>| {
        let within = |name: &[u8]| {
            // What a header has stands after it, and not in it.
            let from =
                node.nodes.iter().position(|node| node.name == name).map_or(node.nodes.len(), |at| at + 1);
            let rest = &node.nodes[from..];
            let is_next = |node: &Node<'_>| BANDS.iter().flatten().any(|&name| node.name == name);
            &rest[..rest.iter().position(is_next).unwrap_or(rest.len())]
        };
        Layout {
            name: node.words(0),
            flags: node.number(1),
            right: node.child("rght").or(node.child("lft")),
            left: node.child("lft"),
            bands: BANDS.map(|names| names.map(within)),
        }
    };
    parts.nodes.iter().filter(|node| node.name == b"lay").map(of).collect()
}

/// A column of a page, a header or a frame.
struct Edges {
    /// How far its edges are from that of the paper or the frame.
    left: Length,
    right: Length,
    tabs: Vec<TabStop>,
}

/// The columns, each with its edges and its own tab stops.
fn edges(node: &Node<'_>) -> Vec<Edges> {
    const MOST: i64 = 60;
    let mut values = node.values.iter().skip(14).map(|line| number(line));
    let count = values.next().unwrap_or(0).clamp(0, MOST);
    let mut columns = Vec::new();
    for _ in 0..count {
        let (Some(left), Some(right)) = (values.next(), values.next()) else { break };
        let stops = values.next().unwrap_or(0);
        let [left, right] = [left, right].map(|place| Length::twips(place.clamp(0, 200_000)));
        columns.push(Edges { left, right, tabs: styles::tabs(stops, values.by_ref()) });
    }
    columns
}

/// The tab stops of a page, a header or a frame, which are those of its first column.
pub(crate) fn tabs(node: &Node<'_>) -> Vec<TabStop> {
    edges(node).into_iter().next().map(|column| column.tabs).unwrap_or_default()
}

impl Layout<'_> {
    /// That of a file without any.
    pub(crate) fn none() -> Self {
        Layout { name: &[], flags: ALL_PAGES, right: None, left: None, bands: [[&[]; 2]; 2] }
    }

    /// Its tab stops.
    pub(crate) fn tabs(&self) -> Vec<TabStop> {
        self.right.map(tabs).unwrap_or_default()
    }

    /// The left margin.
    pub(crate) fn margin(&self) -> Length {
        self.right.map_or(Length::ZERO, |page| Length::twips(page.number(3).clamp(0, 31_680)))
    }

    /// How high its paper is, in twips.
    pub(crate) fn height(&self) -> i64 {
        self.right.map_or(15_840, |page| page.number(0))
    }

    /// Left pages have a layout of their own.
    fn has_left(&self) -> bool {
        self.flags & ALL_PAGES == 0 && self.left.is_some()
    }

    /// Left pages have a header or a footer of their own.
    pub(crate) fn has_left_bands(&self) -> bool {
        self.has_left() && self.bands.iter().any(|[_, left]| !left.is_empty())
    }

    pub(crate) fn is_mirrored(&self) -> bool {
        self.has_left() && self.flags & MIRRORED != 0
    }
}

impl<'a> Reader<'a> {
    /// The paper, with headers and footers in its margins.
    fn paper(&mut self, layout: usize) -> Page {
        let layout = &self.layouts[layout];
        let Some(page) = layout.right else { return Page::default() };
        let twips = |line: usize| Length::twips(page.number(line).clamp(0, 200_000));
        let margins = Sides { left: twips(3), top: twips(4), bottom: twips(6), right: twips(7) };
        let (height, width) = (twips(0), twips(1));
        let is_paper = |side: Length, margins: Length| {
            (Length::points(36)..=Length::points(72 * 100)).contains(&side) && side > margins
        };
        // A header is in a frame at the top of the page, with margins of its own; a footer in one at the bottom.
        let edge = |[right, left]: [&[Node<'_>]; 2], most: Length| {
            let frame = crate::file::find(right, "frmlay").or(crate::file::find(left, "frmlay"));
            let edge = frame.map(|frame| Length::twips(frame.number(4)));
            edge.filter(|edge| (Length::ZERO..=most).contains(edge)).unwrap_or(most.scaled(1, 2))
        };
        let [headers, footers] = layout.bands;
        let (header, footer) = (edge(headers, margins.top), edge(footers, margins.bottom));
        let (flags, line) = (page.number(8), page.number(12));
        // Left pages with other margins that are not those of the right ones the other way round.
        let differs = layout.left.filter(|_| layout.has_left()).is_some_and(|left| {
            let of = |node: &Node<'_>| [3, 7].map(|line| node.number(line));
            let mut right = of(page);
            if layout.is_mirrored() {
                right.reverse();
            }
            right.iter().zip(of(left)).any(|(a, b)| (a - b).abs() > 20)
        });
        if differs {
            self.lose(What::Section, How::Approximated);
        }
        if flags & LINES_AROUND != 0 && line != 0 {
            self.lose(What::Section, How::Dropped);
        }
        if !is_paper(width, margins.left + margins.right) || !is_paper(height, margins.top + margins.bottom) {
            self.lose(What::Section, How::Replaced);
            return Page::default();
        }
        Page { width, height, margins, gutter: Length::ZERO, header, footer }
    }

    /// The columns, of which there are the edges from that of the paper.
    fn columns(&mut self, layout: usize) -> Columns {
        let Some(page) = self.layouts[layout].right else { return Columns::default() };
        let edges = edges(page);
        let count = edges.len().max(1);
        let mut columns = Columns {
            count: count as u16,
            line: count > 1 && page.number(8) & LINE_BETWEEN != 0,
            ..Columns::default()
        };
        if count == 1 {
            return columns;
        }
        let next = edges.iter().skip(1).map(|next| Some(next.left)).chain([None]);
        let uneven: Vec<_> = edges
            .iter()
            .zip(next)
            .map(|(own, next)| Column {
                width: own.right - own.left,
                gap: next.map_or(Length::ZERO, |next| next - own.right),
            })
            .collect();
        if uneven.iter().any(|column| column.width <= Length::ZERO || column.gap < Length::ZERO) {
            self.lose(What::Section, How::Replaced);
            return columns;
        }
        columns.gap = uneven[0].gap;
        // Twips go not always into a page by the number of its columns.
        let near = |a: Length, b: Length| (a - b).smallest().abs() <= Length::twips(20).smallest();
        let gaps = uneven[..uneven.len() - 1].iter().all(|column| near(column.gap, columns.gap));
        if !gaps || !uneven.iter().all(|column| near(column.width, uneven[0].width)) {
            columns.uneven = uneven;
        }
        columns
    }

    /// A section with this layout, but without its text. `page` is which page it begins on, if that is known, and `before` says that
    /// there is one before it.
    pub(crate) fn section(
        &mut self,
        layout: usize,
        page: Option<usize>,
        before: bool,
    ) -> Result<Section, Error> {
        self.budget.memory(size_of::<Section>())?;
        let mut section = Section {
            start: SectionStart::Page,
            page: self.paper(layout),
            columns: self.columns(layout),
            ..Section::default()
        };
        let Layout { flags, bands, .. } = self.layouts[layout];
        let has_left = self.layouts[layout].has_left();
        let mut numbers = Numbers::default();
        for (is_footer, [right, left]) in bands.into_iter().enumerate() {
            let left = if has_left && !left.is_empty() { left } else { right };
            let other = self.band(right, layout, false, &mut numbers)?;
            let even = if self.document.even_pages_differ {
                self.again(|reader| reader.band(left, layout, false, &mut Numbers::default()))?
            } else {
                None
            };
            *bands_of(&mut section, is_footer == 1) = Bands { other, even, first: None };
        }
        // A header can begin on the second page, and so can the number in it.
        let first = page.unwrap_or(usize::from(!before));
        let starts_later = numbers.start.is_some_and(|(_, page)| page as usize == first + 1 && first > 0);
        let later = [HEADER_LATER, FOOTER_LATER].map(|bit| flags & bit != 0);
        let mut differs = false;
        for (is_footer, [right, _]) in bands.into_iter().enumerate() {
            let is_later = later[is_footer];
            differs |= is_later && bands_of(&mut section, is_footer == 1).other.is_some();
            let band = if is_later {
                None
            } else {
                self.again(|reader| reader.band(right, layout, starts_later, &mut Numbers::default()))?
            };
            bands_of(&mut section, is_footer == 1).first = band;
        }
        differs |= starts_later;
        section.first_page_differs = differs;
        for bands in [&mut section.headers, &mut section.footers] {
            if !differs {
                bands.first = None;
            }
            // One that is not there would be that of the section before.
            let none = || before.then(|| vec![Block::Paragraph(Paragraph::default())]);
            bands.other = bands.other.take().or_else(none);
            if differs {
                bands.first = bands.first.take().or_else(none);
            }
            if self.document.even_pages_differ {
                bands.even = bands.even.take().or_else(none);
            }
        }
        self.numbers_of_pages(&mut section, numbers, page, before);
        Ok(section)
    }

    /// The numbers that the pages of a section have by those that its headers and footers show.
    pub(crate) fn numbers_of_pages(
        &mut self,
        section: &mut Section,
        numbers: Numbers,
        page: Option<usize>,
        before: bool,
    ) {
        section.page_numbers = numbers.kind.unwrap_or_default();
        let Some((start, from)) = numbers.start else { return };
        let ahead = i64::from(start) - i64::from(from);
        if before && ahead == self.pages_ahead {
            return;
        }
        self.pages_ahead = ahead;
        let page = match page {
            Some(page) => page as i64,
            None if !before => 1,
            None => return self.lose(What::Section, How::Approximated),
        };
        if i64::from(from) > page + 1 {
            // Pages before that show no number.
            self.lose(What::Field, How::Approximated);
        }
        match u32::try_from(page + ahead) {
            Ok(1) if !before => {}
            Ok(first) => section.first_page = Some(first),
            Err(_) => self.lose(What::Section, How::Approximated),
        }
    }

    /// The same as before, of which what is lost counts only once.
    fn again<T>(&mut self, read: impl FnOnce(&mut Self) -> Result<T, Error>) -> Result<T, Error> {
        let losses = self.losses.clone();
        let done = read(self);
        self.losses = losses;
        done
    }

    /// A header or a footer, if there is anything in it.
    fn band(
        &mut self,
        nodes: &'a [Node<'a>],
        layout: usize,
        hides_numbers: bool,
        numbers: &mut Numbers,
    ) -> Result<Option<Vec<Block>>, Error> {
        let mut flow = Flow::new(Of::Band);
        flow.numbers = *numbers;
        flow.hides_numbers = hides_numbers;
        let mut size = [0; 2];
        if let (Some(frame), Some(page)) = (crate::file::find(nodes, "frmlay"), self.layouts[layout].right) {
            flow.tabs = tabs(frame);
            // Its edges are not always those of the text.
            let apart =
                |line: usize| Length::twips((frame.number(line) - page.number(line)).clamp(-31_680, 31_680));
            flow.shift = [apart(3), apart(7)];
            size[0] = frame.number(1) - frame.number(3) - frame.number(7);
        }
        let mut blocks = Vec::new();
        for node in nodes {
            match node.text {
                Some(mut text) => blocks.extend(self.counted_apart(&mut text, &mut flow)?),
                None => blocks.extend(self.inside(std::slice::from_ref(node), size, Length::ZERO, &flow)?),
            }
        }
        *numbers = flow.numbers;
        Ok((!is_blank(&blocks)).then_some(blocks))
    }
}

/// Whether nothing is in these blocks.
pub(crate) fn is_blank(blocks: &[Block]) -> bool {
    blocks.iter().all(|block| matches!(block, Block::Paragraph(own) if own.is_empty()))
}

/// The headers or the footers.
pub(crate) fn bands_of(section: &mut Section, is_footer: bool) -> &mut Bands {
    if is_footer { &mut section.footers } else { &mut section.headers }
}
