//! Pages: paper, margins, columns, headers and footers, and what stands on a page beside its text.

use std::collections::HashSet;

use docmeleon_core::{Error, How, Length, What};
use docmeleon_text::{
    Bands, Block, Column, Columns, NumberKind, Page, Paragraph, Section, SectionStart, Sides,
};

use crate::layouts::Layout;
use crate::objects::{Id, tag};
use crate::read::{Flow, Of, Reader, is_blank};

/// Which pages a layout is for.
const LEFT: u16 = 2;
/// A frame that stands on one page.
const ONE_PAGE: u16 = 8;

/// The numbers of pages that a header or a footer shows.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Numbers {
    pub(crate) kind: Option<NumberKind>,
    /// The first number, and how many pages come before the one that has it.
    pub(crate) start: Option<(u16, u16)>,
}

/// A section of the document while its text is read.
#[derive(Default)]
pub(crate) struct Open {
    pub(crate) section: Section,
    /// What stands on its pages beside the text: what comes before that, and what after it.
    pub(crate) before: Vec<Block>,
    pub(crate) after: Vec<Block>,
}

/// The layouts of a page: that of all or of right pages, and that of left ones.
struct Pages<'a> {
    main: &'a Layout<'a>,
    left: Option<&'a Layout<'a>>,
}

impl<'a> Reader<'a> {
    /// What is in a layout.
    pub(crate) fn within(&mut self, of: &Layout<'a>) -> Result<Vec<&'a Layout<'a>>, Error> {
        let mut out = Vec::new();
        let mut seen = HashSet::new();
        let mut next = of.node.inner;
        while let Some(id) = next.filter(|id| seen.insert(*id)) {
            self.budget.memory(64)?;
            let Some(own) = self.layouts.get(Some(id)) else { break };
            next = own.node.next;
            out.push(own);
        }
        Ok(out)
    }

    /// The layouts for left and right pages are in that of the page, or in the one that it is based on if it has nothing in it.
    fn pages(&mut self, page: Id) -> Result<Option<(Pages<'a>, Option<Id>)>, Error> {
        let Some(own) = self.layouts.get(Some(page)).filter(|own| own.tag == tag::PAGE) else {
            return Ok(None);
        };
        let content = own.content;
        let mut within = self.within(own)?;
        if within.is_empty()
            && let Some(base) = self.layouts.get(own.base)
        {
            within = self.within(base)?;
        }
        within.retain(|own| own.tag == tag::PAGE);
        let left = within.iter().position(|own| own.pages == LEFT).map(|at| within.swap_remove(at));
        let main = within.into_iter().next();
        let (main, left) = match (main, left) {
            (Some(main), left) => (main, left),
            (None, left) => (own, left),
        };
        Ok(Some((Pages { main, left }, content)))
    }

    /// Whether left pages of this layout have a header or a footer of their own.
    pub(crate) fn has_left_bands(&mut self, page: Id) -> Result<bool, Error> {
        let Some((Pages { left: Some(left), .. }, _)) = self.pages(page)? else { return Ok(false) };
        for band in self.within(left)? {
            if matches!(band.tag, tag::HEADER | tag::FOOTER) && self.says_anything(band.content)? {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// How large the paper is. A size counts only from a layout on of which somebody has set it; else it is that of the printer that
    /// the document was made for.
    fn paper(&self, page: &Layout<'a>) -> [Length; 2] {
        let mut is_own = false;
        let own = self.layouts.inherited(page, |layout| {
            is_own |= layout.has_own_height();
            layout.size().filter(|_| is_own)
        });
        own.or(self.printer)
            .or_else(|| self.layouts.inherited(page, Layout::size))
            .unwrap_or([Length::points(612), Length::points(792)])
    }

    fn page(&mut self, pages: &Pages<'a>, bands: &[Vec<&'a Layout<'a>>; 2]) -> Page {
        let margins =
            |layout: &Layout<'a>| self.layouts.inherited(layout, Layout::margins).unwrap_or_default();
        let sides = margins(pages.main).map(|side| side.max(Length::ZERO));
        let [left, top, right, bottom] = sides;
        if let Some(even) = &pages.left {
            let [even_left, _, even_right, _] = margins(even);
            let near = |a: Length, b: Length| (a - b).smallest().abs() <= Length::points(1).smallest();
            let is = |a: Length, b: Length| near(a, left) && near(b, right);
            self.is_mirrored |= is(even_right, even_left) && !near(left, right);
            self.differs |= !is(even_right, even_left);
        } else {
            self.differs |= left != right;
        }
        let [width, height] = self.paper(pages.main);
        // A header stands as far from the top as its own margin says, and a footer from the bottom.
        let edge = |bands: &[&'a Layout<'a>], at: usize, most: Length| {
            let own = bands.first().and_then(|band| self.layouts.inherited(band, Layout::margins));
            own.map(|own| own[at])
                .filter(|edge| (Length::ZERO..=most).contains(edge))
                .unwrap_or(most.scaled(1, 2))
        };
        let (header, footer) = (edge(&bands[0], 1, top), edge(&bands[1], 3, bottom));
        let is_paper = |side: Length, margins: Length| {
            (Length::points(36)..=Length::points(72 * 100)).contains(&side) && side > margins
        };
        if !is_paper(width, left + right) || !is_paper(height, top + bottom) {
            self.lose(What::Section, How::Replaced);
            return Page::default();
        }
        let margins = Sides { left, top, right, bottom };
        Page { width, height, margins, gutter: Length::ZERO, header, footer }
    }

    fn columns(&mut self, page: &Layout<'a>) -> Columns {
        let own = self.layouts.inherited(page, Layout::columns).unwrap_or_default();
        let (Some([first, gap]), Some((_, rest))) = (own.first(), own.split_last()) else {
            return Columns::default();
        };
        if own.len() < 2 {
            return Columns::default();
        }
        let near = |a: Length, b: Length| (a - b).smallest().abs() <= Length::points(1).smallest();
        if own.iter().any(|[width, gap]| *width <= Length::ZERO || *gap < Length::ZERO) {
            self.lose(What::Section, How::Replaced);
            return Columns { count: own.len() as u16, ..Columns::default() };
        }
        let is_even =
            own.iter().all(|[width, _]| near(*width, *first)) && rest.iter().all(|[_, own]| near(*own, *gap));
        let last = own.len() - 1;
        let uneven = own
            .iter()
            .enumerate()
            .map(|(at, &[width, gap])| Column { width, gap: if at == last { Length::ZERO } else { gap } });
        Columns {
            count: own.len() as u16,
            gap: *gap,
            line: false,
            uneven: if is_even { Vec::new() } else { uneven.collect() },
        }
    }

    /// A section with this layout, but without its text, and which text that is.
    pub(crate) fn section(&mut self, page: Id, is_new: bool) -> Result<(Open, Option<Id>), Error> {
        self.budget.memory(size_of::<Section>())?;
        let Some((pages, content)) = self.pages(page)? else {
            self.damage();
            return Ok((Open::default(), None));
        };
        let within = self.within(pages.main)?;
        let of = |layouts: &[&'a Layout<'a>], tag: u16| -> Vec<&'a Layout<'a>> {
            layouts.iter().filter(|own| own.tag == tag).copied().collect()
        };
        let main = [tag::HEADER, tag::FOOTER].map(|tag| of(&within, tag));
        let left = match &pages.left {
            Some(left) => {
                let within = self.within(left)?;
                Some([tag::HEADER, tag::FOOTER].map(|tag| of(&within, tag)))
            }
            None => None,
        };
        let before = !self.document.sections.is_empty();
        let mut section = Section {
            start: SectionStart::Page,
            page: self.page(&pages, &main),
            columns: self.columns(pages.main),
            ..Section::default()
        };
        let edges = [section.page.margins.left, section.page.margins.right];
        let width = section.page.width;
        // Frames that stand on all pages are as if they were in the header or the footer, if they are in its place.
        let mut on_pages = [Vec::new(), Vec::new()];
        let mut open = Open::default();
        let mut frames: Vec<_> = within.into_iter().filter(|own| is_frame(own)).collect();
        frames.sort_by_key(|frame| frame.top());
        for frame in frames {
            let (top, size) = (frame.top().unwrap_or(Length::ZERO), frame.size().unwrap_or_default());
            let height = section.page.height;
            let is_below = top + top + size[1] > height;
            let is_in_margin = if is_below {
                top >= height - section.page.margins.bottom - Length::points(1)
            } else {
                top + size[1] <= section.page.margins.top + Length::points(1)
            };
            if frame.pages != ONE_PAGE && frame.from <= 1 && is_in_margin {
                on_pages[usize::from(is_below)].push(frame);
                continue;
            }
            let mut flow = Flow::new(Of::Inner, width - edges[0] - edges[1]);
            let blocks = self.placed(frame, &mut flow)?;
            if !blocks.is_empty() {
                self.lose(What::Object, How::Approximated);
            }
            if is_below || (frame.pages == ONE_PAGE && frame.from > 1) {
                open.after.extend(blocks);
            } else {
                open.before.extend(blocks);
            }
        }
        let mut numbers = Numbers::default();
        let mut later = [false; 2];
        for at in 0..2 {
            let flow = BandFlow { edges, width, frames: &on_pages[at], hides_numbers: false };
            let own = self.band(&main[at], &flow, &mut numbers)?;
            later[at] = own.1;
            let even = if self.document.even_pages_differ {
                let left = left.as_ref().map_or(&main[at], |left| &left[at]);
                self.again(|reader| reader.band(left, &flow, &mut Numbers::default()))?.0
            } else {
                None
            };
            *bands_of(&mut section, at == 1) = Bands { other: own.0, even, first: None };
        }
        // A header can begin on the second page, and so can the number in it.
        let hides_numbers = numbers.start.is_some_and(|(_, before)| before > 0);
        let mut differs = hides_numbers;
        for at in 0..2 {
            differs |= later[at] && bands_of(&mut section, at == 1).other.is_some();
            if !later[at] {
                let flow = BandFlow { edges, width, frames: &on_pages[at], hides_numbers };
                let first = self.again(|reader| reader.band(&main[at], &flow, &mut Numbers::default()))?.0;
                bands_of(&mut section, at == 1).first = first;
            }
        }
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
        section.page_numbers = numbers.kind.unwrap_or_default();
        if let Some((first, pages)) = numbers.start {
            // In the same text it only begins anew if it says a number of its own.
            let first = first.saturating_sub(pages);
            let is_said = if is_new { before || first != 1 } else { first > 1 };
            section.first_page = is_said.then_some(first.into());
        }
        open.section = section;
        Ok((open, content))
    }

    /// The same as before, of which what is lost counts only once.
    pub(crate) fn again<T>(&mut self, read: impl FnOnce(&mut Self) -> Result<T, Error>) -> Result<T, Error> {
        let losses = self.losses.clone();
        let done = read(self);
        self.losses = losses;
        done
    }

    /// A header or a footer, if there is anything in it, and whether it begins on the second page. Of more than one the first that has
    /// anything holds.
    fn band(
        &mut self,
        bands: &[&'a Layout<'a>],
        on: &BandFlow<'_, 'a>,
        numbers: &mut Numbers,
    ) -> Result<(Option<Vec<Block>>, bool), Error> {
        let mut out = (Vec::new(), false);
        for band in bands {
            let [left, _, right, _] = self.layouts.inherited(band, Layout::margins).unwrap_or_default();
            let mut flow = Flow::new(Of::Band, on.width - left - right);
            // Its edges are not always those of the text.
            flow.shift = [left - on.edges[0], right - on.edges[1]];
            flow.numbers = *numbers;
            flow.hides_numbers = on.hides_numbers;
            let mut blocks = self.text_apart(band.content, &mut flow)?;
            for frame in self.within(band)?.iter().filter(|own| is_frame(own)) {
                blocks.extend(self.placed(frame, &mut flow)?);
            }
            if !is_blank(&blocks) {
                *numbers = flow.numbers;
                out = (blocks, band.from > 1);
                break;
            }
        }
        for frame in on.frames {
            let mut flow = Flow::new(Of::Band, on.width - on.edges[0] - on.edges[1]);
            flow.numbers = *numbers;
            flow.hides_numbers = on.hides_numbers;
            let blocks = self.placed(frame, &mut flow)?;
            if !blocks.is_empty() {
                self.lose(What::Object, How::Approximated);
                *numbers = flow.numbers;
            }
            out.0.extend(blocks);
        }
        Ok(((!is_blank(&out.0)).then_some(out.0), out.1))
    }
}

/// What a header or a footer is on.
struct BandFlow<'b, 'a> {
    /// The left and the right margin of the page, and its width.
    edges: [Length; 2],
    width: Length,
    frames: &'b [&'a Layout<'a>],
    hides_numbers: bool,
}

/// Whether it is a frame with something in it. Pages have also some that only say how new ones begin.
fn is_frame(own: &Layout<'_>) -> bool {
    let has_content = own.content.is_some() || own.tag == tag::GROUP;
    matches!(own.tag, tag::FRAME | tag::TABLE_FRAME | tag::GROUP) && has_content
}

/// The headers or the footers.
fn bands_of(section: &mut Section, is_footer: bool) -> &mut Bands {
    if is_footer { &mut section.footers } else { &mut section.headers }
}

/// The paper of the printer that the document was made for: what Windows keeps of a printer stands in the outermost document.
pub(crate) fn printer(document: &[u8]) -> Option<[Length; 2]> {
    const NAME: usize = 32;
    const HAS_PAPER: u16 = 2;
    const HAS_SIZE: u16 = 0xc;
    const LANDSCAPE: u16 = 2;
    let u16_at = |at: usize| document.get(at..at + 2).map(|two| u16::from_le_bytes([two[0], two[1]]));
    (6..document.len()).find_map(|start| {
        let [version, _, size, extra, fields, _, turn, paper, height, width] = {
            let mut own = [0; 10];
            for (at, own) in own.iter_mut().enumerate() {
                *own = u16_at(start + NAME + 2 * at)?;
            }
            own
        };
        // Before it stands how long it is, with what the driver of the printer adds.
        let rest = i32::from(u16_at(start - 4)?) - i32::from(size) - i32::from(extra);
        let is_one = matches!(version >> 8, 3 | 4)
            && size >= 40
            && (0..=64).contains(&rest)
            && u16_at(start - 2)? == 0
            && matches!(u16_at(start - 6)?, 1 | 2);
        if !is_one {
            return None;
        }
        let known = match paper {
            1 | 2 => Some([612, 792]),
            3 => Some([792, 1224]),
            5 => Some([612, 1008]),
            7 => Some([522, 756]),
            8 => Some([842, 1191]),
            9 | 10 => Some([595, 842]),
            11 => Some([420, 595]),
            13 => Some([516, 729]),
            _ => None,
        };
        let of_paper = known.filter(|_| fields & HAS_PAPER != 0).map(|size| size.map(Length::points));
        // In tenths of a millimetre.
        let tenth = |n: u16| Length::points(72).scaled(n.into(), 254);
        let own = (fields & HAS_SIZE == HAS_SIZE && height > 1000 && width > 1000)
            .then(|| [tenth(width), tenth(height)]);
        let [width, height] = of_paper.or(own)?;
        Some(if turn == LANDSCAPE { [height, width] } else { [width, height] })
    })
}
