//! From the parts of a file to a document.

use std::collections::HashMap;

use docmeleon_core::{Budget, Error, How, Length, Limits, Losses, Place, What};
use docmeleon_text::*;

use crate::file::File;
use crate::flow::{Lines, NEW_PAGE, Of, Reader};
use crate::looks;
use crate::numbers::Counts;
use crate::parts::{Band, PageLayout};

/// What a document has whose looks say nothing.
const USUAL_FONT: &str = "Geneva";
const USUAL_SIZE: i64 = 12;
const USUAL_TAB: Length = Length::points(36);
/// The bits of a header or a footer.
const ODD_PAGES: u16 = 1;
const EVEN_PAGES: u16 = 2;
const HEADER: u16 = 4;
const FOOTER: u16 = 8;
/// About so many letters are on a page.
const LETTERS_OF_PAGE: usize = 3000;

/// Reads the document in a file, and says what of it the document does not have.
pub fn read(file: &File<'_>, limits: &Limits) -> Result<(Document, Losses), Error> {
    let mut budget = Budget::new(limits);
    let parts = file.parts_within(&mut budget)?;
    if is_odd(&parts.stories[0].text) {
        return Err(Error::NotThisFormat);
    }
    let mut lines = [Lines::default(), Lines::default(), Lines::default()];
    for (lines, story) in lines.iter_mut().zip(&parts.stories) {
        *lines = Lines::new(story, &parts.looks, &mut budget)?;
    }
    let mut reader = Reader {
        parts: &parts,
        document: Document::default(),
        losses: Losses::new(),
        budget,
        lines,
        looks: Vec::new(),
        page: None,
        look_styles: Vec::new(),
        ruler_styles: Vec::new(),
        widths: [Length::ZERO; 3],
        counts: Counts::default(),
        paragraph: 0,
        next_mark: 0,
        next_note: 0,
        pictures: Vec::new(),
    };
    reader.document()?;
    Ok((reader.document, reader.losses))
}

/// Whether the start of a text has more signs than any text has. Some damaged files have other things there.
fn is_odd(text: &[u8]) -> bool {
    let start = &text[..text.len().min(1000)];
    let is_other = |byte: &&u8| matches!(byte, 0 | 2..=8 | 0x0e | 0x13..=0x1b | 0x1e | 0x1f | 0x7f);
    start.iter().filter(is_other).count() > 2 + start.len() / 32
}

/// What a page is beside its margins: where the text is.
#[derive(Clone, Copy)]
struct Paper {
    page: Page,
    columns: u16,
    gap: Length,
    widths: [Length; 3],
}

impl Paper {
    fn new(layout: Option<&PageLayout>) -> Option<Paper> {
        let PageLayout { paper, text, column, columns, gap } = layout?;
        let between = |from: i16, to: i16| Length::points(i64::from(to) - i64::from(from));
        let margins = Sides {
            top: between(paper[0], text[0]),
            right: between(text[3], paper[3]),
            bottom: between(text[2], paper[2]),
            left: between(paper[1], text[1]),
        };
        let page = Page {
            width: between(paper[1], paper[3]),
            height: between(paper[0], paper[2]),
            margins,
            header: margins.top,
            footer: margins.bottom,
            ..Page::default()
        };
        let (all, one) = (between(text[1], text[3]), between(column[1], column[3]));
        let sides = [margins.top, margins.right, margins.bottom, margins.left];
        let is_right = all > Length::ZERO
            && page.height > margins.top + margins.bottom
            && sides.iter().all(|&side| side >= Length::ZERO)
            && *columns <= 60;
        let one = if one > Length::ZERO && one <= all { one } else { all };
        is_right.then_some(Paper {
            page,
            columns: *columns,
            gap: Length::points((*gap).max(0).into()),
            widths: [one, all, all],
        })
    }
}

/// What begins at a place in the text.
#[derive(Clone, Debug, Default)]
struct Start {
    /// The place, which is behind a new page.
    at: usize,
    /// The headers and footers, by their places in the list of them.
    bands: Vec<usize>,
    restart: Option<(NumberKind, u32)>,
    pictures: Vec<u16>,
}

impl Reader<'_> {
    fn document(&mut self) -> Result<(), Error> {
        let parts = self.parts;
        if parts.is_damaged {
            self.losses.add(What::Damage, How::Dropped, Place::Document);
        }
        if parts.has_objects {
            self.losses.add(What::Object, How::Approximated, Place::Document);
        }
        let paper = Paper::new(parts.page.as_ref());
        if paper.is_none() && parts.page.is_some() {
            self.losses.add(What::Section, How::Replaced, Place::Document);
        }
        let width = Page::default().width - Length::points(144);
        let paper = paper.unwrap_or(Paper {
            page: Page::default(),
            columns: 1,
            gap: Length::ZERO,
            widths: [width; 3],
        });
        self.widths = paper.widths;
        self.defaults()?;
        self.styles()?;
        self.draw()?;
        let starts = self.starts()?;
        self.document.even_pages_differ =
            parts.bands.iter().any(|band| matches!(band.kind & 3, ODD_PAGES | EVEN_PAGES));
        let len = parts.stories[0].text.len();
        // How high the headers and footers are that hold, for odd and even pages.
        let mut heights = [[0; 2]; 2];
        for (at, start) in starts.iter().enumerate() {
            let end = starts.get(at + 1).map_or(len, |next| next.at);
            self.budget.memory(size_of::<Section>())?;
            let mut section = Section {
                columns: Columns { count: paper.columns, gap: paper.gap, ..Columns::default() },
                ..Section::default()
            };
            if let Some((kind, first)) = start.restart {
                (section.page_numbers, section.first_page) = (kind, Some(first));
            } else if let Some(before) = self.document.sections.last() {
                section.page_numbers = before.page_numbers;
            }
            for &picture in &start.pictures {
                self.page_picture(picture, &mut section.blocks)?;
            }
            // A header shows how far the numbers have come on its page: with those of the first line that is there.
            let mut counts = None;
            let text = &parts.stories[0].text[start.at..end];
            let blank = text.iter().take_while(|byte| matches!(byte, b'\r' | b' ')).count();
            let line =
                text[blank..].iter().position(|&byte| byte == b'\r').map(|len| start.at + blank + len + 1);
            if let Some(line) = line.filter(|&line| line < end) {
                section.blocks.extend(self.blocks(Of::Text, start.at..line)?);
                counts = Some(self.counts.clone());
                section.blocks.extend(self.blocks(Of::Text, line..end)?);
            } else {
                section.blocks.extend(self.blocks(Of::Text, start.at..end)?);
            }
            let after = counts.map(|counts| std::mem::replace(&mut self.counts, counts));
            for &number in &start.bands {
                let first = number.checked_sub(1).map_or(0, |before| parts.bands[before].end);
                self.band(&parts.bands[number], first, &mut section, &mut heights)?;
            }
            if let Some(after) = after {
                self.counts = after;
            }
            section.page = paper.page;
            let highest = |of: usize| Length::points(heights[of].into_iter().max().unwrap_or(0).into());
            section.page.margins.top = paper.page.margins.top + highest(0);
            section.page.margins.bottom = paper.page.margins.bottom + highest(1);
            self.document.sections.push(section);
        }
        if self.next_note < parts.notes.len() {
            self.losses.add(What::Note, How::Dropped, Place::Document);
        }
        Ok(())
    }

    /// The font and the size that most of the text has.
    fn defaults(&mut self) -> Result<(), Error> {
        let parts = self.parts;
        let story = &parts.stories[0];
        self.budget.memory(16 * parts.looks.len())?;
        let mut counts: HashMap<(u16, u16), usize> = HashMap::new();
        for (at, run) in story.runs.iter().enumerate() {
            let end = story.runs.get(at + 1).map_or(story.text.len(), |next| next.0);
            if let Some(look) = parts.looks.get(usize::from(run.1)) {
                *counts.entry((look.font, look.size)).or_default() += end - run.0;
            }
        }
        let named = |&((number, size), count): &((u16, u16), usize)| {
            let look = crate::Look { size, ..crate::Look::default() };
            Some((
                count,
                std::cmp::Reverse((number, size)),
                looks::font(number, &parts.fonts),
                looks::size(&look)?,
            ))
        };
        self.budget.work(counts.len().saturating_mul(1 + parts.fonts.len()))?;
        let most = counts.iter().map(|(&look, &count)| (look, count)).filter_map(|entry| named(&entry));
        let most = most.max_by_key(|entry| (entry.0, entry.1));
        let (font, size) = most.map(|(_, _, font, size)| (font, size)).unzip();
        let font: looks::Font = font.unwrap_or_default();
        self.page = font.page.or(Some(docmeleon_packing::charset::MAC_ROMAN));
        self.document.default_chars = CharProps {
            font: Some(font.name.unwrap_or_else(|| USUAL_FONT.into())),
            size: Some(size.unwrap_or(Length::points(USUAL_SIZE))),
            ..CharProps::default()
        };
        self.document.default_tab = Some(USUAL_TAB);
        Ok(())
    }

    /// The looks with names as styles for characters, and the rulers with names as styles for paragraphs.
    fn styles(&mut self) -> Result<(), Error> {
        let parts = self.parts;
        let count = parts.named_looks.len() + parts.named_rulers.len();
        self.budget.memory(count * 2 * size_of::<Style>())?;
        self.budget.work(count.saturating_mul(count + parts.fonts.len()))?;
        for named in &parts.named_looks {
            let id = (named.kind == 0 && !named.name.is_empty()).then(|| {
                let id = StyleId(self.document.styles.len() as u32);
                self.document.styles.push(Style {
                    name: looks::text(&named.name, self.page),
                    kind: StyleKind::Character,
                    chars: looks::named_chars(named, &parts.fonts),
                    ..Style::default()
                });
                id
            });
            self.look_styles.push(id);
        }
        for ruler in &parts.named_rulers {
            if ruler.name.is_empty() || self.ruler_styles.iter().any(|(name, _)| *name == ruler.name) {
                continue;
            }
            self.ruler_styles.push((ruler.name.clone(), StyleId(self.document.styles.len() as u32)));
            self.document.styles.push(Style {
                name: looks::text(&ruler.name, self.page),
                paras: looks::paras(ruler, self.widths[0]),
                ..Style::default()
            });
        }
        Ok(())
    }

    /// Where sections start: where headers and footers or the numbers of pages change, and where a page with a picture of its own is.
    fn starts(&mut self) -> Result<Vec<Start>, Error> {
        let parts = self.parts;
        let text = &parts.stories[0].text;
        let mut starts = vec![Start::default()];
        self.budget.memory((parts.bands.len() + parts.restarts.len()) * 4 * size_of::<Start>())?;
        self.budget.work(text.len())?;
        let is_new = |(at, byte): (usize, &u8)| (*byte == NEW_PAGE).then_some(at + 1);
        self.budget.memory(text.iter().filter(|&&byte| byte == NEW_PAGE).count() * size_of::<usize>())?;
        let pages: Vec<usize> =
            std::iter::once(0).chain(text.iter().enumerate().filter_map(is_new)).collect();
        let mut find = |reader: &mut Reader<'_>, at: usize| {
            let found = starts.partition_point(|start| start.at < at);
            if starts.get(found).is_none_or(|start| start.at != at) {
                starts.insert(found, Start { at, ..Start::default() });
            }
            reader.budget.work(starts.len()).map(|()| found)
        };
        // Which page a paragraph ends on, as far as the text says it.
        let mut wanted = Vec::new();
        let bands = parts.bands.iter().map(|band| band.paragraph);
        for paragraph in bands.chain(parts.restarts.iter().map(|restart| restart.paragraph)) {
            let end = self.lines[0].start(paragraph.saturating_add(1)).unwrap_or(text.len());
            let page = pages[pages.partition_point(|&page| page < end.max(1)) - 1];
            let start = self.lines[0].start(paragraph).unwrap_or(text.len());
            // So far down it is on a later page, but nothing says on which.
            if start.saturating_sub(page) > LETTERS_OF_PAGE {
                self.losses.add(What::Header, How::Approximated, Place::Paragraph(paragraph.into()));
            }
            wanted.push(page);
            find(self, page)?;
        }
        let place = |starts: &[Start], at: usize| starts.partition_point(|start| start.at < at);
        let (of_bands, of_numbers) = wanted.split_at(parts.bands.len());
        for (number, &at) in of_bands.iter().enumerate() {
            let found = place(&starts, at);
            starts[found].bands.push(number);
        }
        for (restart, &at) in parts.restarts.iter().zip(of_numbers) {
            let found = place(&starts, at);
            starts[found].restart = Some((restart.kind, restart.start.into()));
        }
        for &(page, picture) in &parts.page_pictures {
            // Without a new page of its own its page is not known: then it stands at the end of what is.
            let at = pages.get(usize::from(page)).or(pages.last()).copied().unwrap_or(0);
            let found = starts.partition_point(|start| start.at <= at) - 1;
            self.budget.memory(8)?;
            starts[found].pictures.push(picture);
        }
        Ok(starts)
    }

    /// A header or a footer, for the pages that it says.
    fn band(
        &mut self,
        band: &Band,
        first: u32,
        section: &mut Section,
        heights: &mut [[u16; 2]; 2],
    ) -> Result<(), Error> {
        let lines = &self.lines[Of::Bands as usize];
        let len = self.parts.stories[Of::Bands as usize].text.len();
        let (from, to) = (lines.start(first), lines.start(band.end).unwrap_or(len));
        let blocks = match from.filter(|&from| from < to) {
            Some(from) => self.blocks(Of::Bands, from..to)?,
            None => {
                self.losses.add(What::Header, How::Dropped, Place::Paragraph(band.paragraph.into()));
                return Ok(());
            }
        };
        let of = match band.kind & (HEADER | FOOTER) {
            FOOTER => 1,
            _ => 0,
        };
        let bands = if of == 0 { &mut section.headers } else { &mut section.footers };
        let differ = self.document.even_pages_differ;
        if band.kind & EVEN_PAGES != 0 && differ {
            bands.even = Some(blocks.clone());
            heights[of][1] = band.height;
        }
        if band.kind & ODD_PAGES != 0 || band.kind & EVEN_PAGES == 0 {
            bands.other = Some(blocks);
            heights[of][0] = band.height;
        }
        Ok(())
    }

    /// A picture that belongs to a page, whatever its text: before the text.
    fn page_picture(&mut self, number: u16, blocks: &mut Vec<Block>) -> Result<(), Error> {
        let mut edges = self.own_edges(number);
        // It counts from the corner of what the printer reaches, as the text does.
        let left = self.parts.page.map_or(0, |page| page.text[1]);
        let width = edges[3].saturating_sub(edges[1]);
        edges[1] = edges[1].saturating_sub(left);
        edges[3] = edges[1].saturating_add(width);
        let placed = crate::Placed { paragraph: 0, edges, picture: number };
        self.placed(&[placed], blocks)
    }
}
