//! From a file to a document.

mod flow;
mod lists;
mod objects;
mod props;

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use docmeleon_core::{Budget, Error, How, Length, Limits, Losses, Place as Where, What};
use docmeleon_packing::charset;
use docmeleon_text::{
    Bands, Block, CharProps, Column, Columns, Document, ParaProps, Section, SectionStart, Sides, StyleId,
};

use crate::colors;
use crate::file::{Content, File, Kind, Parts, Version};
use crate::group::Frame;
use crate::text::{SectionLook, Text};
use props::{FontUse, Plain};

/// Reads the document in a file, and says what of it the document does not have. A drawing, a spreadsheet and the others are
/// [`Error::NoText`].
pub fn read(file: &File<'_>, limits: &Limits) -> Result<(Document, Losses), Error> {
    match file.kind() {
        Some(Kind::Text) => {}
        Some(_) => return Err(Error::NoText),
        None => return Err(Error::NotThisFormat),
    }
    let mut budget = Budget::new(limits);
    let parts = file.parts_within(&mut budget)?;
    let mut reader = Reader::new(&parts, file.version(), budget)?;
    reader.document()?;
    Ok((reader.document, reader.losses))
}

/// The properties of paragraphs with one ruler, and the style that those are beyond.
type Paras = (Option<StyleId>, ParaProps);

struct Reader<'a> {
    parts: &'a Parts<'a>,
    version: Version,
    /// What is in the data sets, by their numbers.
    sets: HashMap<u16, &'a Content<'a>>,
    /// Those that are in the document already.
    shown: HashSet<u16>,
    fonts: HashMap<u16, FontUse>,
    colors: [[u8; 3]; 256],
    /// The size and the font that most of the text has.
    plain: Plain,
    paras: HashMap<u16, Paras>,
    styles: HashMap<u16, Option<StyleId>>,
    /// What the styles of the document come to.
    full_styles: Vec<(CharProps, ParaProps)>,
    document: Document,
    losses: Losses,
    budget: Budget,
    paragraph: u64,
}

impl<'a> Reader<'a> {
    fn new(parts: &'a Parts<'a>, version: Version, mut budget: Budget) -> Result<Reader<'a>, Error> {
        budget.memory(parts.sets.len() * 2 * size_of::<(u16, &Content<'_>)>())?;
        let mut sets = HashMap::new();
        for set in &parts.sets {
            // The first with a number has it.
            sets.entry(set.number).or_insert(&set.content);
        }
        let mut losses = Losses::new();
        for _ in 0..parts.damaged {
            losses.add(What::Damage, How::Dropped, Where::Document);
        }
        Ok(Reader {
            parts,
            version,
            sets,
            shown: HashSet::new(),
            fonts: HashMap::new(),
            colors: colors::colors(),
            plain: Plain::default(),
            paras: HashMap::new(),
            styles: HashMap::new(),
            full_styles: Vec::new(),
            document: Document::default(),
            losses,
            budget,
            paragraph: 0,
        })
    }

    fn lose(&mut self, what: What, how: How) {
        self.losses.add(what, how, Where::Paragraph(self.paragraph));
    }

    fn document(&mut self) -> Result<(), Error> {
        let Some(set) = self.parts.sets.first() else { return Ok(()) };
        let Content::Text(text) = &set.content else { return Ok(()) };
        self.info();
        self.shown.insert(set.number);
        self.fonts()?;
        self.plain(text)?;
        // The program's own distance, where a ruler has no tab.
        self.document.default_tab = Some(Length::points(36));
        // It leaves the first or the last line of a paragraph alone on a page.
        self.document.default_paras.widow_control = Some(false);
        let objects = self.objects_of_pages(text)?;
        let flows = self.main(text, objects)?;
        // As many as there are texts between their signs, if a file is not damaged.
        let looks: &[SectionLook] = &text.sections;
        for (number, blocks) in flows.into_iter().enumerate() {
            self.budget.memory(size_of::<Section>())?;
            let mut section = match looks.get(number) {
                Some(look) => self.section(look, number)?,
                None => self.old_section(set.number)?,
            };
            section.blocks = blocks;
            if number == 0 {
                section.start = SectionStart::Page;
                let first = u32::try_from(self.parts.page.first_page);
                section.first_page = first.ok().filter(|&n| n != 1).or(section.first_page);
            }
            self.document.sections.push(section);
        }
        Ok(())
    }

    fn info(&mut self) {
        let summary = &self.parts.summary;
        let said = |text: &[u8]| Some(charset::mac_roman_text(text)).filter(|text| !text.trim().is_empty());
        let info = &mut self.document.info;
        info.title = said(summary.title);
        info.subject = said(summary.category);
        info.comment = said(summary.description);
        info.author = said(summary.author);
        info.keywords = said(summary.keywords);
        if said(summary.version).is_some() {
            self.losses.add(What::Info, How::Dropped, Where::Document);
        }
    }

    /// A section with the page of the document.
    fn plain_section(&mut self) -> Section {
        let setup = &self.parts.page;
        let mut section = Section::default();
        let points = |n: u16| Length::points(n.into());
        let [top, left, bottom, right] = setup.margins.map(points);
        let (width, height) = (points(setup.width), points(setup.height));
        let inch = Length::points(72);
        if width - left - right < inch || height - top - bottom < inch {
            self.losses.add(What::Section, How::Replaced, Where::Document);
            return section;
        }
        let page = &mut section.page;
        (page.width, page.height) = (width, height);
        page.margins = Sides { top, right, bottom, left };
        // Headers and footers start at the margins, and the text makes room for them.
        (page.header, page.footer) = (top, bottom);
        section
    }

    fn columns(&self, count: u16, widths: &[u16; 9], gaps: &[u16; 9]) -> Columns {
        let count = usize::from(count).min(widths.len());
        let points = |n: u16| Length::points(n.into());
        if count < 2 || widths[..count].contains(&0) {
            return Columns::default();
        }
        // The last one may be a point wider, where they do not go evenly in the page.
        let (first, last) = (widths[0], widths[count - 1]);
        let is_even = widths[..count - 1].iter().all(|&width| width == first)
            && last.abs_diff(first) < count as u16
            && gaps[..count - 1].iter().all(|&gap| gap == gaps[0]);
        let mut columns = Columns { count: count as u16, gap: points(gaps[0]), ..Columns::default() };
        if !is_even {
            let all = widths.iter().zip(gaps).take(count).enumerate();
            columns.uneven = all
                .map(|(number, (&width, &gap))| Column {
                    width: points(width),
                    gap: if number + 1 < count { points(gap) } else { Length::ZERO },
                })
                .collect();
        }
        columns
    }

    /// A section since version 4.
    fn section(&mut self, look: &SectionLook, number: usize) -> Result<Section, Error> {
        let mut section = self.plain_section();
        section.columns = self.columns(look.columns, &look.widths, &look.gaps);
        section.start = match look.start {
            0 => SectionStart::Continuous,
            2 => SectionStart::EvenPage,
            3 => SectionStart::OddPage,
            _ => SectionStart::Page,
        };
        // The first says it in the head of the file.
        section.first_page = (number > 0 && !look.goes_on).then_some(look.first_page.into());
        let [right, left, right_foot, left_foot] = look.bands;
        for (is_footer, right, left) in [(false, right, left), (true, right_foot, left_foot)] {
            let mut bands = Bands::default();
            if right != 0 {
                bands.other = Some(self.band(right)?);
            }
            if left != right {
                bands.even = Some(if left == 0 { Vec::new() } else { self.band(left)? });
                self.document.even_pages_differ = true;
            }
            *(if is_footer { &mut section.footers } else { &mut section.headers }) = bands;
        }
        section.first_page_differs = look.title_page && look.bands != [0; 4];
        Ok(section)
    }

    /// The only section of a document of versions 1 and 2.
    fn old_section(&mut self, main: u16) -> Result<Section, Error> {
        let mut section = self.plain_section();
        let (count, widths, gaps) = &self.parts.page.columns;
        section.columns = self.columns(*count, widths, gaps);
        // The frame of the main text, and next to it those of the header and the footer.
        let shows = |frame: &&Frame<'_>, set: u16| frame.kind == Frame::SET && frame.set == set;
        let layer = self.parts.sets.iter().find_map(|set| match &set.content {
            Content::Frames(frames) => Some((frames, frames.iter().find(|frame| shows(frame, main))?)),
            _ => None,
        });
        let Some((frames, text)) = layer else { return Ok(section) };
        for frame in frames.iter().filter(|frame| frame.flags & Frame::IS_BAND != 0) {
            let blocks = self.band(frame.set.into())?;
            let bands = match frame.place.top < text.place.top {
                true => &mut section.headers,
                false => &mut section.footers,
            };
            bands.other = Some(blocks);
        }
        Ok(section)
    }

    /// The text of a header or a footer. More than one section may have the same.
    fn band(&mut self, set: u32) -> Result<Vec<Block>, Error> {
        let content = u16::try_from(set).ok().and_then(|set| self.sets.get(&set).copied());
        let Some(Content::Text(text)) = content else {
            self.losses.add(What::Header, How::Dropped, Where::Document);
            return Ok(Vec::new());
        };
        let shown = std::mem::take(&mut self.shown);
        self.shown.insert(set as u16);
        let blocks = self.flow(text, 1);
        self.shown = shown;
        blocks
    }

    /// The paragraphs of a text that is not the main one.
    fn flow(&mut self, text: &'a Text<'a>, depth: usize) -> Result<Vec<Block>, Error> {
        Ok(self.flows(text, Vec::new(), depth)?.swap_remove(0))
    }
}

/// A name that many things have.
fn shared(name: &str) -> Arc<str> {
    Arc::from(name)
}
