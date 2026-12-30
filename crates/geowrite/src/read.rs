//! From a file to a document.

use docmeleon_core::{Budget, Error, How, Length, Limits, Losses, Place, What};
use docmeleon_text::{Bands, Block, Break, Document, Page, Section};

use crate::boxes::{BandBox, Inside, Object, band, objects};
use crate::file::{File, word};
use crate::flow::Flow;
use crate::letters::words;
use crate::old::Old;
use crate::pages::{Pages, Sheet, TEXT};
use crate::story::{Elements, End, Facts, Maker};

/// Reads the document in a file, and says what of it the document does not have.
pub fn read(file: &File<'_>, limits: &Limits) -> Result<(Document, Losses), Error> {
    let mut budget = Budget::new(limits);
    if file.is_old() {
        let old = Old::of(file, &mut budget)?.ok_or(Error::NotThisFormat)?;
        let pages = Pages::of_old(&old);
        let mut reader = Reader::new(file, &pages, old.looks.elements(), budget, Losses::new())?;
        reader.text(&old.flow, Vec::new())?;
        reader.old_bands(&old)?;
        return Ok(reader.done());
    }
    let pages = Pages::of(file, &mut budget)?.ok_or(Error::NotThisFormat)?;
    let flow = Flow::of(file, pages.text, TEXT, &mut budget)?.ok_or(Error::NotThisFormat)?;
    let objects = objects(file, pages.map.objects, &mut budget)?;
    let mut losses = Losses::new();
    let elements = Elements::of(file, &pages.map, &mut budget, &mut losses)?;
    let mut reader = Reader::new(file, &pages, elements, budget, losses)?;
    reader.text(&flow, objects)?;
    reader.bands()?;
    Ok(reader.done())
}

struct Reader<'a> {
    file: &'a File<'a>,
    pages: &'a Pages<'a>,
    maker: Maker<'a>,
    document: Document,
    /// What the file says of each section of the document. One that is not in its list has the margins of the first one.
    sheets: Vec<Option<Sheet<'a>>>,
}

/// The header or the footer of a master page: its paragraphs, and how far it is from the edge of the paper.
#[derive(Clone, Default)]
struct Band {
    blocks: Vec<Block>,
    room: Option<Length>,
}

impl<'a> Reader<'a> {
    fn new(
        file: &'a File<'a>,
        pages: &'a Pages<'a>,
        elements: Elements<'a>,
        budget: Budget,
        losses: Losses,
    ) -> Result<Reader<'a>, Error> {
        let mut document = Document::default();
        let facts = Facts { made: file.made(), changed: pages.map.changed, sections: pages.sheets.len() };
        let maker = Maker::new(file, elements, facts, budget, losses, &mut document)?;
        Ok(Reader { file, pages, maker, document, sheets: Vec::new() })
    }

    fn done(mut self) -> (Document, Losses) {
        let said = |bytes: &[u8]| Some(words(bytes)).filter(|text| !text.is_empty());
        self.document.info.title = said(self.file.name());
        self.document.info.comment = said(self.file.notes());
        self.document.pictures = self.maker.pictures;
        (self.document, self.maker.losses)
    }

    /// The main text, with the boxes of each page after the text of that page.
    fn text(&mut self, flow: &Flow, objects: Vec<Object>) -> Result<(), Error> {
        self.maker.tell_links(flow);
        let height = i64::from(self.pages.map.height.max(1));
        let mut boxes = Vec::new();
        for object in objects {
            match object.inside {
                Inside::Text(block, chunk) => {
                    let page = object.top.max(0) / height;
                    boxes.push((page, object.top, object.left, block, chunk));
                }
                Inside::Picture => self.maker.losses.add(What::Picture, How::Dropped, Place::Document),
                Inside::Shape => self.maker.losses.add(What::Object, How::Dropped, Place::Document),
            }
        }
        boxes.sort_unstable();
        // Up to where in the text the box has to wait.
        let parts = &self.pages.parts;
        let ends = |page: i64| parts.iter().filter(|part| part.page <= page).map(|part| part.end).max();
        let mut last = None;
        let boxes: Vec<_> = boxes
            .into_iter()
            .map(|(page, _, _, block, chunk)| {
                if last.is_none_or(|(of, _)| of != page) {
                    last = Some((page, ends(page).unwrap_or(0)));
                }
                (last.map_or(0, |(_, end)| end), block, chunk)
            })
            .collect();
        self.maker.budget.work(parts.len().saturating_mul(boxes.len()))?;
        let mut boxes = boxes.into_iter().peekable();

        let mut at = 0;
        let mut before = End::Section;
        while before != End::Text {
            let (section, is_loose) = self.section(at)?;
            let mut blocks = Vec::new();
            let columns = section.columns.count;
            loop {
                let (paragraph, next, end) = self.maker.paragraph(flow, at, &self.document)?;
                // What ends a page or a section stands on a line of its own: that is no paragraph.
                let is_mark = matches!(end, End::Break | End::Section) && before == End::Paragraph;
                if !is_mark || !paragraph.inlines.is_empty() {
                    blocks.push(Block::Paragraph(paragraph));
                }
                (at, before) = (next, end);
                let is_due = |page_end: usize| page_end <= at || end == End::Text;
                while let Some((_, block, chunk)) = boxes.next_if(|&(page_end, ..)| is_due(page_end)) {
                    self.boxed(block, chunk, &mut blocks)?;
                }
                match end {
                    End::Paragraph => {}
                    End::Break if columns > 1 => self.maker.starts = Some(Break::Column),
                    End::Break if is_loose && self.pages.is_on_page_of_last(at) => {}
                    End::Break => self.maker.starts = Some(Break::Page),
                    End::Section | End::Text => break,
                }
            }
            self.maker.budget.memory(size_of::<Section>())?;
            self.document.sections.push(Section { blocks, ..section });
        }
        Ok(())
    }

    /// The section that begins at a place in the text, without its text, and whether its columns are put together in one.
    fn section(&mut self, at: usize) -> Result<(Section, bool), Error> {
        let count = self.document.sections.len();
        let mut section = Section::default();
        let place = self.pages.section(at, count);
        let sheet = self.pages.sheets.get(place).or(self.pages.sheets.first()).copied();
        self.sheets.push(sheet);
        let mut is_loose = false;
        if let Some(sheet) = sheet {
            section.page = sheet.page(&self.pages.map);
            section.columns = sheet.columns();
            self.maker.budget.work(self.pages.parts.len())?;
            is_loose = self.pages.stretch(place, &mut section.page, &mut section.columns);
            if is_loose {
                self.maker.losses.add(What::Object, How::Approximated, Place::Document);
            }
            section.first_page = sheet.first_page().filter(|&number| count > 0 || number != 1);
        }
        Ok((section, is_loose))
    }

    /// The text of a box, after all that is in `blocks`.
    fn boxed(&mut self, block: u16, chunk: u16, blocks: &mut Vec<Block>) -> Result<(), Error> {
        let Some(flow) = Flow::of(self.file, block, chunk, &mut self.maker.budget)? else {
            self.maker.losses.add(What::Damage, How::Dropped, Place::Document);
            return Ok(());
        };
        if flow.text.is_empty() {
            return Ok(());
        }
        self.maker.losses.add(What::Object, How::Approximated, Place::Document);
        self.paragraphs(&flow, blocks)
    }

    fn paragraphs(&mut self, flow: &Flow, blocks: &mut Vec<Block>) -> Result<(), Error> {
        self.maker.tell_links(flow);
        let mut at = 0;
        loop {
            let (paragraph, next, end) = self.maker.paragraph(flow, at, &self.document)?;
            blocks.push(Block::Paragraph(paragraph));
            at = next;
            if end == End::Text {
                return Ok(());
            }
        }
    }

    /// Headers and footers, which are on master pages: one for all pages of a section, or two that take turns.
    fn bands(&mut self) -> Result<(), Error> {
        let sheets = std::mem::take(&mut self.sheets);
        self.document.even_pages_differ = sheets.iter().flatten().any(|sheet| sheet.masters()[1].is_some());
        // The number of the page that a section begins on.
        let mut number = 1;
        // Whether a section before had headers and footers, on odd and on even pages: what is not said goes on.
        let mut had = [[false; 2]; 2];
        for (n, sheet) in sheets.into_iter().enumerate() {
            let Some(sheet) = sheet else { continue };
            number = sheet.first_page().unwrap_or(number);
            let [first, second] = sheet.masters();
            let page = self.document.sections[n].page;
            let first = self.master(first, page)?;
            let mut masters = match second {
                Some(second) => [first, self.master(Some(second), page)?],
                None => [first.clone(), first],
            };
            if second.is_some() && number.is_multiple_of(2) {
                masters.swap(0, 1);
            }
            number = number.saturating_add(sheet.pages());

            let section = &mut self.document.sections[n];
            let [header, footer] = &masters[0];
            section.page.header = header.room.unwrap_or(section.page.header);
            section.page.footer = footer.room.unwrap_or(section.page.footer);
            let [odd, even] = masters.map(|bands| bands.map(|band| band.blocks));
            let mut said = |blocks: Vec<Block>, side: usize, which: usize| {
                let is_said = had[side][which] || !blocks.is_empty();
                had[side][which] = is_said;
                is_said.then_some(blocks)
            };
            let [header, footer] = odd;
            section.headers = Bands { other: said(header, 0, 0), ..Bands::default() };
            section.footers = Bands { other: said(footer, 0, 1), ..Bands::default() };
            if self.document.even_pages_differ {
                let [header, footer] = even;
                section.headers.even = said(header, 1, 0);
                section.footers.even = said(footer, 1, 1);
            }
        }
        Ok(())
    }

    /// A header or a footer.
    fn band(
        &mut self,
        is_header: bool,
        found: &BandBox,
        flow: &Flow,
        page: Page,
        own: &mut Band,
    ) -> Result<(), Error> {
        if flow.text.is_empty() {
            return Ok(());
        }
        // One that its user put elsewhere, as a box, stands at the edge like all others.
        let right = page.width - found.left - found.width;
        let below = page.height - found.top - found.height;
        let room = if is_header { found.top } else { below };
        if room >= Length::ZERO && room <= page.height.scaled(1, 3) {
            own.room = Some(room);
            if found.left >= Length::ZERO && right >= Length::ZERO {
                self.maker.less = [found.left - page.margins.left, right - page.margins.right];
            }
        }
        let done = self.paragraphs(flow, &mut own.blocks);
        self.maker.less = [Length::ZERO; 2];
        done
    }

    /// The headers and footers of a document from before version 2, which has one section.
    fn old_bands(&mut self, old: &Old) -> Result<(), Error> {
        let Some(page) = self.document.sections.first().map(|section| section.page) else { return Ok(()) };
        let mut bands = [[Band::default(), Band::default()], [Band::default(), Band::default()]];
        for (bands, texts) in bands.iter_mut().zip(&old.bands) {
            for ((n, own), (flow, found)) in bands.iter_mut().enumerate().zip(texts) {
                self.band(n == 0, found, flow, page, own)?;
            }
        }
        let [title, [header, footer]] = bands;
        let section = &mut self.document.sections[0];
        section.page.header = header.room.or(title[0].room).unwrap_or(page.header);
        section.page.footer = footer.room.or(title[1].room).unwrap_or(page.footer);
        let said = |blocks: Vec<Block>| Some(blocks).filter(|blocks| !blocks.is_empty());
        let [title_header, title_footer] = title.map(|band| said(band.blocks));
        section.first_page_differs = old.has_title;
        section.headers = Bands { other: said(header.blocks), first: title_header, ..Bands::default() };
        section.footers = Bands { other: said(footer.blocks), first: title_footer, ..Bands::default() };
        Ok(())
    }

    /// The header and the footer of a master page. What else stands on it is on all pages too.
    fn master(&mut self, block: Option<u16>, page: Page) -> Result<[Band; 2], Error> {
        let mut bands = [Band::default(), Band::default()];
        let Some(block) = block else { return Ok(bands) };
        for (n, own) in bands.iter_mut().enumerate() {
            let place = self.file.block(block).map_or([0; 2], |own| [26, 28].map(|at| word(own, at + 4 * n)));
            let Some(found) = band(self.file, place[1], place[0]) else { continue };
            let (block, chunk) = found.text;
            let Some(flow) = Flow::of(self.file, block, chunk, &mut self.maker.budget)? else { continue };
            self.band(n == 0, &found, &flow, page, own)?;
        }
        let mut objects = objects(self.file, block, &mut self.maker.budget)?;
        objects.sort_by_key(|object| (object.top, object.left));
        for object in objects {
            match object.inside {
                Inside::Text(block, chunk) => {
                    let band = &mut bands[usize::from(Length::points(object.top) > page.height.scaled(1, 2))];
                    self.boxed(block, chunk, &mut band.blocks)?;
                }
                Inside::Picture => self.maker.losses.add(What::Picture, How::Dropped, Place::Document),
                Inside::Shape => self.maker.losses.add(What::Object, How::Dropped, Place::Document),
            }
        }
        Ok(bands)
    }
}
