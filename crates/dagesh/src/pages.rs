//! Sections: the page, columns, headers and footers.
//!
//! What a section does not say is as in the one before it.

use std::collections::BTreeMap;

use docmeleon_core::{Error, How, Length, What};
use docmeleon_text::{
    Bands, Block, Break, Column, Columns, InlineKind, Page, Paragraph, Section, SectionStart,
};

use crate::file::Tag;
use crate::looks::{length, points};
use crate::read::Reader;
use crate::tables::{Room, RoomKind};

/// More columns than this no page has.
const MOST_COLUMNS: u32 = 40;
/// Text is at least this wide and high.
const LEAST: Length = Length::points(36);
/// The room between columns, if a file does not say it: a quarter of an inch.
const GAP: Length = Length::points(18);

/// Which header or footer it is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Band {
    is_footer: bool,
    pages: Pages,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Pages {
    All,
    First,
    Even,
    Odd,
}

/// The section that is open, and what goes on in the next one.
#[derive(Debug, Default)]
pub(crate) struct Sheet {
    page: Page,
    count: u32,
    /// How wide columns are, and the room behind them, by their numbers from 1.
    widths: BTreeMap<u32, Length>,
    gaps: BTreeMap<u32, Length>,
    has_line: bool,
    /// The first column is at the right.
    is_backward: bool,
    start: SectionStart,
    first_page_differs: bool,
    /// What holds only for this section: a tag said that it began, its number of the first page, and its headers and footers.
    is_open: bool,
    first_page: Option<u32>,
    bands: [Bands; 2],
    /// Whether it has no header, or no footer, of those before it.
    is_off: [bool; 2],
    /// Whether a section before it has a header, or a footer.
    has_before: [bool; 2],
}

impl Sheet {
    /// How wide the text is, or its first column.
    pub(crate) fn text_width(&self) -> Length {
        let page = &self.page;
        let whole = page.width - page.margins.left - page.margins.right;
        self.widths.get(&1).copied().filter(|_| self.count > 1).unwrap_or(whole)
    }

    fn columns(&self) -> Columns {
        let count = self.count.clamp(1, MOST_COLUMNS);
        let mut columns = Columns { count: count as u16, line: self.has_line, ..Columns::default() };
        if count == 1 {
            return Columns { line: false, ..columns };
        }
        let gap = |number| self.gaps.get(&number).copied().unwrap_or(GAP);
        columns.gap = gap(1);
        let width = self.widths.get(&1);
        let is_even = (2..count).all(|number| gap(number) == columns.gap)
            && (2..=count).all(|number| self.widths.get(&number) == width);
        if !is_even {
            let one = |number| {
                let gap = if number < count { gap(number) } else { Length::ZERO };
                self.widths.get(&number).map(|&width| Column { width, gap })
            };
            columns.uneven = (1..=count).map(one).collect::<Option<_>>().unwrap_or_default();
        }
        columns
    }
}

impl Reader {
    /// Takes a tag if it is about the page or about a section. The tags for the first section have the same names as those for the
    /// others, without `SX` before them.
    pub(crate) fn about_page(&mut self, tag: &Tag<'_>) -> Result<bool, Error> {
        let name = tag.name();
        if self.about_band(name, tag)? {
            return Ok(true);
        }
        let word = tag.words().next().unwrap_or_default();
        let unit = self.unit;
        // More than nothing, and for the paper at least so much that there is room for text.
        let across = || length(word, unit).filter(|length| *length >= Length::ZERO);
        let down = || points(word).filter(|length| *length >= Length::ZERO);
        let page = &mut self.sheet.page;
        let (to, value) = match name.strip_prefix(b"SX").unwrap_or(name) {
            b"TM" => (&mut page.margins.top, down()),
            b"BM" => (&mut page.margins.bottom, down()),
            b"LM" => (&mut page.margins.left, across()),
            b"RM" => (&mut page.margins.right, across()),
            b"HDD" => (&mut page.header, down()),
            b"FTD" => (&mut page.footer, down()),
            b"PAW" => (&mut page.width, across()),
            b"PAH" => (&mut page.height, down()),
            other => return self.about_section(other, tag),
        };
        match value {
            Some(value) => *to = value,
            None => self.lose(What::Section, How::Dropped),
        }
        Ok(true)
    }

    fn about_section(&mut self, name: &[u8], tag: &Tag<'_>) -> Result<bool, Error> {
        let mut words = tag.words();
        let first = words.next().unwrap_or_default();
        let number = first.parse::<u32>().ok();
        let unit = self.unit;
        let sheet = &mut self.sheet;
        match name {
            b"SECT" => {
                self.end_section_if_open()?;
                self.sheet.is_open = true;
            }
            b"/SECT" => self.end_section()?,
            b"COLS" => {
                sheet.count = number.filter(|count| (1..=MOST_COLUMNS).contains(count)).unwrap_or(1);
                sheet.widths.clear();
                sheet.gaps.clear();
                if number != Some(sheet.count) {
                    self.lose(What::Section, How::Dropped);
                }
            }
            b"COLW" | b"COLG" => {
                let width = length(words.next().unwrap_or_default(), unit);
                let number = number.filter(|number| (1..=MOST_COLUMNS).contains(number));
                let Some((number, width)) = number.zip(width).filter(|(_, width)| *width >= Length::ZERO)
                else {
                    self.lose(What::Section, How::Dropped);
                    return Ok(true);
                };
                let to = if name == b"COLW" { &mut sheet.widths } else { &mut sheet.gaps };
                to.insert(number, width);
            }
            b"LINEBETCOL" => sheet.has_line = number.is_some_and(|number| number != 0),
            b"DD" => sheet.is_backward = first == "R",
            b"BCONT" => sheet.start = SectionStart::Continuous,
            b"BPAGE" => sheet.start = SectionStart::Page,
            b"PGNRESTART" => sheet.first_page = Some(number.unwrap_or(1)),
            b"TBDEF" | b"TBDF" => {
                let distance = length(first, unit).filter(|length| *length > Length::ZERO);
                // The model has one for the whole document.
                if name == b"TBDEF" {
                    self.document.default_tab = distance;
                } else if distance != self.document.default_tab {
                    self.lose(What::ParagraphFormat, How::Dropped);
                }
            }
            // Which paper it is by a number of Windows, and which way it lies: its size says the same.
            b"PAPER" | b"ORIENT" => {}
            b"PB" => self.put(InlineKind::Break(Break::Page))?,
            b"CB" => self.put(InlineKind::Break(Break::Column))?,
            _ => return Ok(false),
        }
        Ok(true)
    }

    fn about_band(&mut self, name: &[u8], tag: &Tag<'_>) -> Result<bool, Error> {
        let is_footer = match name {
            b"HDR" | b"/HDR" | b"HDROFF" => false,
            b"FTR" | b"/FTR" | b"FTROFF" => true,
            _ => return Ok(false),
        };
        let is_it = move |kind| matches!(kind, RoomKind::Band(band, _) if band.is_footer == is_footer);
        if name.ends_with(b"OFF") {
            self.sheet.is_off[usize::from(is_footer)] = true;
        } else if name.starts_with(b"/") {
            self.end_room(is_it)?;
        } else {
            let pages = match tag.rest() {
                b"F" => Pages::First,
                b"E" => Pages::Even,
                b"O" => Pages::Odd,
                _ => Pages::All,
            };
            self.end_paragraph()?;
            self.budget.depth(self.rooms.len())?;
            self.budget.memory(size_of::<Room>())?;
            let kind = RoomKind::Band(Band { is_footer, pages }, self.budget.memory_left());
            self.rooms.push(Room { kind, ..Room::default() });
        }
        Ok(true)
    }

    /// Takes a header or a footer that is done.
    pub(crate) fn band(&mut self, band: Band, blocks: Vec<Block>, before: usize) -> Result<(), Error> {
        // It may have to be there for the first page and for the even ones too.
        let size = before.saturating_sub(self.budget.memory_left());
        self.budget.memory(size.saturating_mul(2))?;
        let sheet = &mut self.sheet;
        let bands = &mut sheet.bands[usize::from(band.is_footer)];
        let to = match band.pages {
            Pages::All | Pages::Odd => &mut bands.other,
            Pages::First => {
                sheet.first_page_differs = true;
                &mut bands.first
            }
            Pages::Even => {
                self.document.even_pages_differ = true;
                &mut bands.even
            }
        };
        if to.replace(blocks).is_some() {
            self.lose(What::Header, How::Dropped);
        }
        Ok(())
    }

    fn end_section_if_open(&mut self) -> Result<(), Error> {
        self.end_paragraph()?;
        let is_empty = self.rooms.len() == 1 && self.rooms[0].blocks.is_empty();
        if self.sheet.is_open || !is_empty { self.end_section() } else { Ok(()) }
    }

    /// Ends the section, and all that is open in it.
    pub(crate) fn end_section(&mut self) -> Result<(), Error> {
        self.end_link(true)?;
        self.end_rooms(1)?;
        self.end_table()?;
        let mut blocks =
            self.rooms.first_mut().map(|room| std::mem::take(&mut room.blocks)).unwrap_or_default();
        let sheet = &mut self.sheet;
        let is_nothing = blocks.is_empty() && !sheet.is_open;
        if is_nothing && !self.document.sections.is_empty() {
            return Ok(());
        }
        self.budget.memory(size_of::<Section>() + 6 * size_of::<Block>())?;
        if blocks.is_empty() {
            blocks.push(Block::Paragraph(Paragraph::default()));
        }
        let mut page = sheet.page;
        let margins = page.margins;
        let is_too_small = page.width < margins.left + margins.right + LEAST
            || page.height < margins.top + margins.bottom + LEAST;
        if is_too_small {
            page = Page::default();
        }
        let bands = std::mem::take(&mut sheet.bands);
        let is_off = std::mem::take(&mut sheet.is_off);
        if is_off == [true; 2] && bands.iter().all(|bands| bands.first.is_none()) {
            sheet.first_page_differs = false;
        }
        let mut done = Vec::new();
        for (at, mut bands) in bands.into_iter().enumerate() {
            if is_off[at] && sheet.has_before[at] {
                // One that is not there would be that of the section before.
                let nothing = || Some(vec![Block::Paragraph(Paragraph::default())]);
                bands.other = bands.other.or_else(nothing);
            }
            sheet.has_before[at] |= bands != Bands::default();
            done.push(bands);
        }
        let footers = done.pop().unwrap_or_default();
        let headers = done.pop().unwrap_or_default();
        let columns = sheet.columns();
        // The first column at the right, and the page that is not used.
        let is_lost = sheet.is_backward && columns.count > 1;
        self.document.sections.push(Section {
            start: sheet.start,
            page,
            columns,
            first_page: sheet.first_page.take(),
            first_page_differs: sheet.first_page_differs,
            headers,
            footers,
            blocks,
            ..Section::default()
        });
        sheet.is_open = false;
        if is_too_small {
            self.lose(What::Section, How::Replaced);
        }
        if is_lost {
            self.lose(What::Section, How::Approximated);
        }
        Ok(())
    }

    /// Gives first pages and even ones the headers and footers that hold for all pages, where they have none of their own but others
    /// of their kind have.
    pub(crate) fn finish_pages(&mut self) {
        let has_even = self.document.even_pages_differ;
        for section in &mut self.document.sections {
            let has_first = section.first_page_differs;
            for bands in [&mut section.headers, &mut section.footers] {
                if has_first && bands.first.is_none() {
                    bands.first.clone_from(&bands.other);
                }
                if has_even && bands.even.is_none() {
                    bands.even.clone_from(&bands.other);
                }
            }
        }
    }
}
