//! The sections of the main text, with their pages, headers and footers.

use docmeleon_core::{Error, How, Length, What};
use docmeleon_text::{Bands, Block, Columns, InlineKind, NumberKind, Page, Section, SectionStart, Sides};

use crate::objects::{Record, twips};
use crate::outlines::numbers;
use crate::parts::{DOCUMENT, Kind};
use crate::read::Reader;
use crate::story::Part;

/// Bits of a section: what it has that the one before it has not.
const COLUMNS: u16 = 0x0007;
const HAS_NEW_NUMBERS: u16 = 0x0020;
/// Paper is no smaller than this, and what is left for the text neither, in twentieths of a point.
const LEAST: u16 = 720;

/// Whether something stands there.
fn shows(blocks: &[Block]) -> bool {
    blocks.iter().any(|block| match block {
        Block::Paragraph(paragraph) => !paragraph.is_empty(),
        Block::Table(_) => true,
    })
}

/// Whether the number of the page is in it.
fn has_page_number(blocks: &[Block]) -> bool {
    blocks.iter().any(|block| match block {
        Block::Paragraph(paragraph) => {
            paragraph.inlines.iter().any(|inline| matches!(inline.kind, InlineKind::Field(_)))
        }
        Block::Table(_) => false,
    })
}

impl Reader<'_> {
    /// The main text.
    pub(crate) fn sections(&mut self, main: u16) -> Result<Vec<Section>, Error> {
        // If the head names none, it is the first document in the file.
        let all = self.parts.owners(DOCUMENT);
        let main = match all.iter().find(|(id, _)| *id == main) {
            Some((id, _)) => *id,
            None => {
                self.lose(What::Damage, How::Replaced);
                all.iter().min_by_key(|(_, place)| *place).map_or(main, |(id, _)| *id)
            }
        };
        let record = Record::of(&self.data((DOCUMENT, main, 1))?.unwrap_or_default());
        let parts = self.story(main, 0, 9)?;
        let page = self.page(&record);
        let mut sections = Vec::new();
        for (at, part) in parts.into_iter().enumerate() {
            sections.push(self.section(at, part, &page)?);
        }
        Ok(sections)
    }

    fn page(&mut self, record: &Record) -> Page {
        let Sides { top, right, bottom, left } = record.margins;
        let has_room = |size: u16, one: u16, other: u16| {
            i32::from(size) - i32::from(one) - i32::from(other) >= i32::from(LEAST)
        };
        if !has_room(record.width, left, right) || !has_room(record.height, top, bottom) {
            self.lose(What::Section, How::Replaced);
            return Page::default();
        }
        Page {
            width: twips(record.width),
            height: twips(record.height),
            margins: record.margins.map(twips),
            gutter: Length::ZERO,
            header: twips(record.header),
            footer: twips(record.footer),
        }
    }

    fn section(&mut self, at: usize, part: Part, page: &Page) -> Result<Section, Error> {
        let Part { section: own, blocks } = part;
        let mut page = *page;
        let kind = numbers(own.numbers);
        if kind.is_none_or(|kind| !kind.is_sure) {
            self.lose(What::Field, How::Approximated);
        }
        let mut band = |reader: &mut Reader<'_>, band: Option<(Kind, u16)>, is_header: bool| {
            let Some((DOCUMENT, id)) = band else { return Ok(Bands::default()) };
            let Some(record) = reader.data((DOCUMENT, id, 1))? else {
                reader.lose(What::Header, How::Dropped);
                return Ok(Bands::default());
            };
            // A header is as far from the edge as its own margin says.
            let margins = Record::of(&record).margins;
            let blocks = reader.band(id, own.numbers)?;
            if !shows(&blocks) {
                return Ok(Bands::default());
            }
            if is_header {
                page.header = twips(margins.top);
            } else {
                page.footer = twips(margins.bottom);
            }
            Ok::<Bands, Error>(Bands { other: Some(blocks), ..Bands::default() })
        };
        let headers = band(self, own.header, true)?;
        let footers = band(self, own.footer, false)?;
        let shows_numbers =
            [&headers, &footers].iter().any(|bands| bands.other.as_deref().is_some_and(has_page_number));
        let count = (own.bits & COLUMNS) + 1;
        let begins_anew = own.bits & HAS_NEW_NUMBERS != 0 && (at > 0 || own.first != 1);
        Ok(Section {
            start: if at == 0 { SectionStart::Page } else { SectionStart::Continuous },
            page,
            columns: Columns {
                count,
                gap: if count > 1 { twips(own.gap) } else { Columns::default().gap },
                ..Columns::default()
            },
            first_page: begins_anew.then_some(own.first.into()),
            page_numbers: kind.filter(|_| shows_numbers).map_or(NumberKind::default(), |kind| kind.kind),
            headers,
            footers,
            blocks,
            ..Section::default()
        })
    }

    /// A header or a footer. Sections share them.
    fn band(&mut self, id: u16, numbers: u16) -> Result<Vec<Block>, Error> {
        if let Some((blocks, cost)) = self.bands.get(&(id, numbers)) {
            self.budget.memory(*cost)?;
            return Ok(blocks.clone());
        }
        let left = self.budget.memory_left();
        // What the main text has shown a header may show again.
        let shown = std::mem::take(&mut self.shown);
        let blocks: Vec<Block> =
            self.story(id, 1, numbers)?.into_iter().flat_map(|part| part.blocks).collect();
        self.shown = shown;
        let cost = left.saturating_sub(self.budget.memory_left());
        self.budget.memory(cost)?;
        self.bands.insert((id, numbers), (blocks.clone(), cost));
        Ok(blocks)
    }
}
