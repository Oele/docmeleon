//! Sections, and the headers and footers of their pages. In these files such things stand somewhere in the text and hold from that
//! page on, until something else is said; in a document they belong to a section.

use docmeleon_core::{Budget, Error};
use docmeleon_text::{
    Alignment, Bands, Block, Columns, Field, FieldKind, Inline, InlineKind, Page, Paragraph, Section,
    SectionStart,
};

use crate::numbers::Shape;

/// Blocks that may be needed more than once, and what they took to make.
#[derive(Clone, Debug, Default)]
pub(crate) struct Kept {
    pub(crate) blocks: Vec<Block>,
    pub(crate) cost: usize,
}

/// On which pages a header or a footer is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum On {
    Both,
    Even,
    Odd,
}

/// Where the numbers of pages stand in the line.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Edge {
    Left,
    Middle,
    Right,
    /// Right on odd pages, left on even ones.
    Outside,
    /// The other way around.
    Inside,
}

/// Numbers that each page shows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct PageNumbers {
    pub(crate) is_on_top: bool,
    pub(crate) edge: Edge,
    pub(crate) shape: Shape,
    /// What stands before and behind them.
    pub(crate) around: [String; 2],
}

/// What is not on the first page of a section.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Hidden {
    pub(crate) header: bool,
    pub(crate) footer: bool,
    pub(crate) numbers: bool,
}

/// The headers or the footers from some page on.
#[derive(Clone, Debug, Default)]
struct Band {
    odd: Option<Kept>,
    even: Option<Kept>,
}

/// Makes the sections.
#[derive(Default)]
pub(crate) struct Pages {
    done: Vec<Section>,
    section: Section,
    header: Band,
    footer: Band,
    numbers: Option<PageNumbers>,
    hidden: Hidden,
    /// Headers, footers or numbers are not those of the section before.
    is_changed: bool,
    /// As far as can be told, all of the section so far is on its first page.
    is_first_page: bool,
    even_pages_differ: bool,
    /// The paragraph that is being read starts a page.
    pub(crate) starts_page: bool,
}

/// Which of the pages that may differ.
#[derive(Clone, Copy, PartialEq)]
enum Which {
    Odd,
    Even,
    First,
}

impl Pages {
    pub(crate) fn new(page: Page) -> Pages {
        let section = Section { page, ..Section::default() };
        Pages { section, is_first_page: true, ..Pages::default() }
    }

    /// Adds what comes next in the text.
    pub(crate) fn add(&mut self, blocks: &mut Vec<Block>, starts_page: bool) {
        if starts_page && !self.section.blocks.is_empty() {
            self.is_first_page = false;
        }
        self.section.blocks.append(blocks);
    }

    /// Whether the paragraph that is being read starts a page and no section.
    pub(crate) fn takes_page_break(&mut self) -> bool {
        std::mem::take(&mut self.starts_page) && !self.section.blocks.is_empty()
    }

    fn begin(&mut self, start: SectionStart, budget: &mut Budget) -> Result<(), Error> {
        budget.memory(2 * size_of::<Section>())?;
        let next = Section {
            start,
            page: self.section.page,
            columns: self.section.columns.clone(),
            page_numbers: self.section.page_numbers,
            align: self.section.align,
            ..Section::default()
        };
        self.end(budget)?;
        self.section = next;
        self.is_first_page = start != SectionStart::Continuous;
        self.starts_page = false;
        Ok(())
    }

    /// A new section starts with other pages.
    pub(crate) fn new_page(&mut self, page: Page, budget: &mut Budget) -> Result<(), Error> {
        if !self.section.blocks.is_empty() {
            self.begin(SectionStart::Page, budget)?;
        }
        self.section.page = page;
        Ok(())
    }

    /// Makes sure that what is said of pages can be said of the section. Returns whether it holds from the right page on.
    fn for_pages(&mut self, budget: &mut Budget) -> Result<bool, Error> {
        if self.section.blocks.is_empty() {
            return Ok(true);
        }
        if self.starts_page {
            self.begin(SectionStart::Page, budget)?;
            return Ok(true);
        }
        if self.is_first_page {
            return Ok(true);
        }
        self.begin(SectionStart::Continuous, budget)?;
        Ok(false)
    }

    /// The text stands in these columns from here on.
    pub(crate) fn columns(&mut self, columns: Columns, budget: &mut Budget) -> Result<(), Error> {
        if self.section.columns == columns {
            return Ok(());
        }
        if !self.section.blocks.is_empty() {
            let start = if self.starts_page { SectionStart::Page } else { SectionStart::Continuous };
            self.begin(start, budget)?;
        }
        self.section.columns = columns;
        Ok(())
    }

    /// The next page has an odd number, or an even one.
    pub(crate) fn start_on(&mut self, is_odd: bool, budget: &mut Budget) -> Result<bool, Error> {
        let is_right = self.for_pages(budget)?;
        if self.section.blocks.is_empty() {
            self.section.start = if is_odd { SectionStart::OddPage } else { SectionStart::EvenPage };
        }
        Ok(is_right)
    }

    /// The page has this number.
    pub(crate) fn number(&mut self, number: u32, budget: &mut Budget) -> Result<bool, Error> {
        let is_right = self.for_pages(budget)?;
        self.section.first_page = Some(number);
        Ok(is_right)
    }

    /// A header, or a footer.
    pub(crate) fn band(
        &mut self,
        is_header: bool,
        on: On,
        blocks: Kept,
        budget: &mut Budget,
    ) -> Result<bool, Error> {
        let is_right = self.for_pages(budget)?;
        let band = if is_header { &mut self.header } else { &mut self.footer };
        match on {
            On::Both => {
                budget.memory(blocks.cost)?;
                *band = Band { odd: Some(blocks.clone()), even: Some(blocks) };
            }
            On::Even => {
                band.even = Some(blocks);
                self.even_pages_differ = true;
            }
            On::Odd => {
                band.odd = Some(blocks);
                self.even_pages_differ = true;
            }
        }
        self.is_changed = true;
        Ok(is_right)
    }

    /// The numbers that pages show, or that they show none.
    pub(crate) fn numbers(
        &mut self,
        numbers: Option<PageNumbers>,
        budget: &mut Budget,
    ) -> Result<bool, Error> {
        if self.numbers == numbers {
            return Ok(true);
        }
        let is_right = self.for_pages(budget)?;
        if let Some(PageNumbers { edge: Edge::Outside | Edge::Inside, .. }) = numbers {
            self.even_pages_differ = true;
        }
        self.section.page_numbers = numbers.as_ref().and_then(|n| n.shape.kind()).unwrap_or_default();
        self.numbers = numbers;
        self.is_changed = true;
        Ok(is_right)
    }

    /// What this page does not show. Returns false if that cannot be said, as it is not the first of a section.
    pub(crate) fn hide(&mut self, hidden: Hidden, budget: &mut Budget) -> Result<bool, Error> {
        if hidden == Hidden::default() {
            return Ok(true);
        }
        if !self.section.blocks.is_empty() && !self.starts_page && !self.is_first_page {
            return Ok(false);
        }
        self.for_pages(budget)?;
        self.hidden.header |= hidden.header;
        self.hidden.footer |= hidden.footer;
        self.hidden.numbers |= hidden.numbers;
        self.is_changed = true;
        Ok(true)
    }

    /// Ends the section: its headers and footers are known now.
    fn end(&mut self, budget: &mut Budget) -> Result<(), Error> {
        budget.memory(2 * size_of::<Section>())?;
        let mut section = std::mem::take(&mut self.section);
        let is_hiding = self.hidden != Hidden::default();
        if self.is_changed {
            section.first_page_differs = is_hiding;
            section.headers = self.bands(true, is_hiding, budget)?;
            section.footers = self.bands(false, is_hiding, budget)?;
        }
        self.is_changed = false;
        self.hidden = Hidden::default();
        self.done.push(section);
        Ok(())
    }

    fn bands(&self, is_header: bool, is_hiding: bool, budget: &mut Budget) -> Result<Bands, Error> {
        Ok(Bands {
            other: Some(self.blocks(is_header, Which::Odd, budget)?),
            even: Some(self.blocks(is_header, Which::Even, budget)?),
            first: if is_hiding { Some(self.blocks(is_header, Which::First, budget)?) } else { None },
        })
    }

    fn blocks(&self, is_header: bool, which: Which, budget: &mut Budget) -> Result<Vec<Block>, Error> {
        let band = if is_header { &self.header } else { &self.footer };
        let (kept, is_hidden) = match which {
            Which::Odd => (&band.odd, false),
            Which::Even => (&band.even, false),
            Which::First if is_header => (&band.odd, self.hidden.header),
            Which::First => (&band.odd, self.hidden.footer),
        };
        let mut blocks = Vec::new();
        if let Some(kept) = kept.as_ref().filter(|_| !is_hidden) {
            budget.memory(kept.cost)?;
            blocks.clone_from(&kept.blocks);
        }
        let has_no_numbers = which == Which::First && self.hidden.numbers;
        if let Some(numbers) = self.numbers.as_ref().filter(|n| n.is_on_top == is_header && !has_no_numbers) {
            budget.memory(4 * size_of::<Paragraph>())?;
            let line = numbers.line(which == Which::Even);
            // Above the header and below the footer.
            blocks.insert(if is_header { 0 } else { blocks.len() }, line);
        }
        Ok(blocks)
    }

    /// All sections, and whether even pages have headers and footers of their own.
    pub(crate) fn finish(mut self, budget: &mut Budget) -> Result<(Vec<Section>, bool), Error> {
        self.end(budget)?;
        if !self.even_pages_differ {
            for section in &mut self.done {
                section.headers.even = None;
                section.footers.even = None;
            }
        }
        Ok((self.done, self.even_pages_differ))
    }
}

impl PageNumbers {
    /// The paragraph that shows them.
    fn line(&self, is_even: bool) -> Block {
        let alignment = match (self.edge, is_even) {
            (Edge::Left, _) | (Edge::Outside, true) | (Edge::Inside, false) => Alignment::Left,
            (Edge::Middle, _) => Alignment::Center,
            (Edge::Right, _) | (Edge::Outside, false) | (Edge::Inside, true) => Alignment::Right,
        };
        let number = Field { kind: FieldKind::PageNumber, result: Vec::new() };
        let [before, behind] = &self.around;
        let text = |text: &String| (!text.is_empty()).then(|| Inline::text(text));
        let parts = [text(before), Some(Inline::new(InlineKind::Field(number))), text(behind)];
        let mut paragraph =
            Paragraph { inlines: parts.into_iter().flatten().collect(), ..Paragraph::default() };
        paragraph.props.alignment = Some(alignment);
        Block::Paragraph(paragraph)
    }
}
