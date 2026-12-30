//! From the tables of a file to a document.

use std::collections::HashMap;

use docmeleon_core::{Budget, Error, How, Length, Limits, Losses, Place, What};
use docmeleon_packing::charset;
use docmeleon_text::{
    Block, Counter, Document, Info, Inline, InlineKind, ListId, Paragraph, Picture, PictureId, PictureKind,
    PlacedPicture, Section, SectionStart,
};

use crate::bytes::{size, wide_text, words};
use crate::drawings::Drawings;
use crate::file::{File, Version, id};
use crate::formats::Formats;
use crate::paragraphs::{Area, alone, has_tab};
use crate::places::{Free, Paper, beside, columns};
use crate::story::{Frame, Stories, Story, What as Content};
use crate::styles::{Known, Said, Styles};

/// In the flags of a frame that stands on all pages: it is their header or their footer.
const IS_HEADER: u16 = 0x1000;
const IS_FOOTER: u16 = 0x2000;

/// Before the words of a box to tick.
const BOX: &str = "☐";

/// Reads the document in a file, and says what of it the document does not have.
pub fn read(file: &File<'_>, limits: &Limits) -> Result<(Document, Losses), Error> {
    let mut budget = Budget::new(limits);
    budget.work(file.to_bytes().len())?;
    let formats = Formats::new(file, &mut budget)?;
    let mut document = Document::default();
    let styles = Styles::new(file, &formats, &mut document, &mut budget)?;
    let drawings = Drawings::new(file, &mut budget)?;
    let mut reader = Reader {
        file,
        formats: &formats,
        budget,
        losses: Losses::new(),
        document,
        styles,
        lists: HashMap::new(),
        counter: Counter::new(),
        drawings: &drawings,
        place: 0,
    };
    reader.document()?;
    Ok((reader.document, reader.losses))
}

pub(crate) struct Reader<'a> {
    file: &'a File<'a>,
    pub(crate) formats: &'a Formats<'a>,
    pub(crate) budget: Budget,
    losses: Losses,
    /// What there is of it already.
    pub(crate) document: Document,
    styles: Styles,
    /// The lists of the document by their numbers in the file.
    pub(crate) lists: HashMap<u16, ListId>,
    pub(crate) counter: Counter,
    drawings: &'a Drawings<'a>,
    /// Where in the file it is.
    pub(crate) place: usize,
}

impl<'a> Reader<'a> {
    pub(crate) fn lose(&mut self, what: What, how: How) {
        self.losses.add(what, how, Place::Byte(self.place as u64));
    }

    /// Says that something was not as it has to be, if it was not.
    fn damage(&mut self, place: Option<usize>) {
        if let Some(place) = place {
            self.losses.add(What::Damage, How::Dropped, Place::Byte(place as u64));
        }
    }

    pub(crate) fn style(&mut self, number: u16) -> Result<Option<Known>, Error> {
        self.styles.get(number, self.formats, &mut self.document, &mut self.budget)
    }

    pub(crate) fn style_of_letters(&mut self, number: u16) -> Result<Option<Said>, Error> {
        self.styles.of_letters(number, self.formats, &mut self.document, &mut self.budget)
    }

    /// How wide the text is between the margins.
    pub(crate) fn text_width(&self) -> Length {
        let page = self.document.sections.last().map(|section| section.page).unwrap_or_default();
        page.width - page.margins.left - page.margins.right
    }

    fn document(&mut self) -> Result<(), Error> {
        let file = self.file;
        let table = file.table(id::TEXT);
        let mut stories = Stories::new(file.to_bytes(), table.place, file.version());
        let text = if table.data.is_empty() {
            self.damage(Some(0));
            Story::default()
        } else {
            stories.story(true, 0, &mut self.budget)?
        };
        self.damage(stories.damage);
        if self.drawings.is_damaged {
            self.damage(Some(file.table(id::DRAWINGS).place));
        }
        self.document.info = self.info();
        let fonts = self.formats.known_fonts.iter().filter(|font| font.says_more());
        self.document.fonts = fonts.cloned().collect();
        self.document.default_tab = self.usual_tab(&text)?;

        let paper = Paper::new(file, self.formats, &mut self.budget)?;
        self.damage(paper.damage);
        let (beside, damage) = beside(file, &text.pages, &paper, self.drawings, &mut self.budget)?;
        self.damage(damage);
        let columns = columns(file, self.formats, &mut self.budget)?;

        let mut first = Section { page: paper.page, ..Section::default() };
        self.bands(&paper, &mut first)?;
        self.document.sections.push(first);
        let mut free = beside.iter().peekable();
        let mut blocks = Vec::new();
        let mut last = None;
        for (number, raw) in text.paragraphs.iter().enumerate() {
            while let Some(beside) = free.next_if(|beside| beside.before <= number) {
                self.free(&beside.what, &mut blocks)?;
            }
            if last != Some(raw.section) {
                if last.is_some() {
                    self.budget.memory(size_of::<Section>())?;
                    let page = paper.page;
                    let next = Section { start: SectionStart::Continuous, page, ..Section::default() };
                    self.end(&mut blocks);
                    self.document.sections.push(next);
                }
                last = Some(raw.section);
                let own = columns.get(usize::from(raw.section));
                if own.is_none() {
                    self.damage(Some(raw.place));
                }
                if let (Some(section), Some(own)) = (self.document.sections.last_mut(), own) {
                    section.columns = own.clone();
                }
            }
            let has_columns = columns.get(usize::from(raw.section)).is_some_and(|own| own.count > 1);
            let area = Area { edge: (!has_columns).then_some(paper.page.margins.left), has_columns };
            self.paragraph(raw, area, 0, &mut blocks)?;
        }
        for beside in free {
            self.free(&beside.what, &mut blocks)?;
        }
        self.end(&mut blocks);
        Ok(())
    }

    /// Ends a section with these as its text.
    fn end(&mut self, blocks: &mut Vec<Block>) {
        if let Some(section) = self.document.sections.last_mut() {
            section.blocks = std::mem::take(blocks);
        }
    }

    /// How far tab stops are apart for most paragraphs with tabs.
    fn usual_tab(&mut self, text: &Story<'_>) -> Result<Option<Length>, Error> {
        let mut counts: HashMap<Length, usize> = HashMap::new();
        for raw in &text.paragraphs {
            self.budget.work(1 + raw.text.units.len())?;
            if let Some(stand) = self.formats.stand(raw.format).filter(|_| has_tab(&raw.text)) {
                *counts.entry(self.formats.usual_tab(&stand)).or_default() += 1;
            }
        }
        let most = counts.into_iter().max_by_key(|&(tab, count)| (count, tab)).map(|(tab, _)| tab);
        let first = self.formats.tabs.first().map(|tabs| tabs.usual);
        Ok(most.or(first).filter(|&tab| tab > Length::ZERO))
    }

    fn info(&mut self) -> Info {
        let (table, version) = (self.file.table(id::INFO), self.file.version());
        let text = |n: usize| {
            // The title, the subject, the author, words to find it by, and a description.
            const PLACES: [usize; 6] = [0, 60, 120, 180, 300, 556];
            let text = if version == Version::Seventh {
                let mut rest = table.data;
                let mut own: &[u8] = &[];
                for _ in 0..=n {
                    let (len, behind) = rest.split_at_checked(4)?;
                    (own, rest) = behind.split_at_checked(size(len, 0).checked_mul(2)?)?;
                }
                wide_text(own)
            } else if version.is_wide() {
                wide_text(table.data.get(2 * PLACES[n]..2 * PLACES[n + 1])?)
            } else {
                let text = table.data.get(PLACES[n]..PLACES[n + 1])?;
                let text = text.split(|&byte| byte == 0).next().unwrap_or_default();
                charset::decode(charset::WINDOWS_WEST, text).into_owned()
            };
            Some(text.trim().to_owned()).filter(|text| !text.is_empty())
        };
        Info { title: text(0), subject: text(1), author: text(2), keywords: text(3), comment: text(4) }
    }

    /// The headers and the footers.
    fn bands(&mut self, paper: &Paper<'a>, section: &mut Section) -> Result<(), Error> {
        // They are counted by themselves.
        let counter = std::mem::take(&mut self.counter);
        let mut masters = paper.masters.iter();
        for free in masters.next().into_iter().flatten() {
            let (y, height, flags) = match free {
                Free::Frame(frame) => {
                    let is_text = matches!(frame.what, Content::Text(_));
                    let [_, y, _, height] = frame.sides.map(i64::from);
                    (y, height, if is_text { frame.flags & (IS_HEADER | IS_FOOTER) } else { 0 })
                }
                Free::Drawing(number) => {
                    let anchor = self.drawings.all.get(*number).map(|own| own.anchor).unwrap_or_default();
                    (anchor.y.into(), anchor.height.into(), 0)
                }
            };
            if flags == 0 && 4 * height > paper.height {
                // What lies behind the text of the whole page.
                self.place = match free {
                    Free::Frame(frame) => frame.place,
                    Free::Drawing(number) => self.drawings.all.get(*number).map_or(0, |own| own.place),
                };
                self.lose(What::Picture, How::Dropped);
                continue;
            }
            let is_header = match flags {
                0 => 2 * y + height < paper.height,
                flags => flags & IS_HEADER != 0,
            };
            let mut blocks = Vec::new();
            match free {
                Free::Frame(frame) if flags != 0 => blocks = self.frame(frame, Area::default(), 0)?,
                _ => self.free(free, &mut blocks)?,
            }
            if blocks.is_empty() {
                continue;
            }
            let (bands, distance) = if is_header {
                (&mut section.headers, self.formats.length(y))
            } else {
                (&mut section.footers, self.formats.length(paper.height - y - height))
            };
            if flags != 0 {
                let distance = distance.max(Length::ZERO);
                *(if is_header { &mut section.page.header } else { &mut section.page.footer }) = distance;
            }
            bands.other.get_or_insert_default().extend(blocks);
        }
        if masters.any(|master| !master.is_empty()) {
            self.lose(What::Header, How::Dropped);
        }
        section.first_page_differs = paper.first_is_bare;
        self.counter = counter;
        Ok(())
    }

    /// Puts something that does not stand in the text into it.
    fn free(&mut self, free: &Free<'a>, blocks: &mut Vec<Block>) -> Result<(), Error> {
        let inside = match free {
            Free::Frame(frame) => self.frame(frame, Area::default(), 0)?,
            Free::Drawing(number) => self.drawing(*number)?,
        };
        if inside.is_empty() {
            return Ok(());
        }
        let has_picture = |inline: &Inline| matches!(inline.kind, InlineKind::Picture(_));
        let what = match &inside[0] {
            Block::Table(_) => What::Table,
            Block::Paragraph(paragraph) if paragraph.inlines.iter().any(has_picture) => What::Picture,
            Block::Paragraph(_) => What::Object,
        };
        self.lose(what, How::Approximated);
        for block in inside {
            Reader::add(blocks, block);
        }
        Ok(())
    }

    /// Puts a block behind others. Tables behind each other would become one, so that there has to be something between them.
    pub(crate) fn add(blocks: &mut Vec<Block>, block: Block) {
        if let (Some(Block::Table(_)), Block::Table(_)) = (blocks.last(), &block) {
            blocks.push(Block::Paragraph(Paragraph::default()));
        }
        blocks.push(block);
    }

    fn drawing(&mut self, number: usize) -> Result<Vec<Block>, Error> {
        let Some(drawing) = self.drawings.all.get(number) else {
            self.lose(What::Damage, How::Dropped);
            return Ok(Vec::new());
        };
        self.place = drawing.place;
        if let Some(place) = drawing.text {
            let mut stories = Stories::new(self.file.to_bytes(), place, self.formats.version);
            let frame = stories.frame(0, &mut self.budget)?;
            self.damage(stories.damage);
            return frame.map_or(Ok(Vec::new()), |frame| self.frame(&frame, Area::default(), 0));
        }
        if drawing.picture > 0 {
            let data = self.drawings.pictures.get(drawing.picture - 1).copied().unwrap_or_default();
            let sides = [drawing.anchor.width, drawing.anchor.height].map(|side| side.max(0).into());
            return Ok(self.picture(data, sides)?.map(alone).into_iter().collect());
        }
        if drawing.words.trim().is_empty() {
            self.lose(What::Object, How::Dropped);
            return Ok(Vec::new());
        }
        self.lose(What::Object, How::Replaced);
        self.budget.memory(drawing.words.len())?;
        Ok(drawing.words.lines().map(|line| alone(InlineKind::Text(line.to_owned()))).collect())
    }

    /// The paragraphs of a frame or a cell.
    pub(crate) fn story(&mut self, story: &Story<'a>, depth: usize) -> Result<Vec<Block>, Error> {
        self.budget.depth(depth)?;
        let mut blocks = Vec::new();
        for raw in &story.paragraphs {
            self.paragraph(raw, Area::default(), depth, &mut blocks)?;
        }
        Ok(blocks)
    }

    /// What is in a frame.
    pub(crate) fn frame(&mut self, frame: &Frame<'a>, area: Area, depth: usize) -> Result<Vec<Block>, Error> {
        self.place = frame.place;
        match &frame.what {
            Content::Text(story) => {
                let blocks = self.story(story, depth)?;
                let is_empty =
                    |block: &Block| matches!(block, Block::Paragraph(paragraph) if paragraph.is_empty());
                if blocks.iter().all(is_empty) {
                    // At most a box.
                    self.lose(What::Object, How::Dropped);
                    return Ok(Vec::new());
                }
                Ok(blocks)
            }
            Content::Table(grid) => Ok(vec![Block::Table(self.table(grid, area.edge, depth)?)]),
            Content::Group(frames) => {
                let mut blocks = Vec::new();
                for frame in frames {
                    let inside = self.frame(frame, area, depth + 1)?;
                    inside.into_iter().for_each(|block| Reader::add(&mut blocks, block));
                }
                Ok(blocks)
            }
            Content::Drawn => {
                self.lose(What::Object, How::Dropped);
                Ok(Vec::new())
            }
            Content::Picture(_) | Content::Tick(_) | Content::Choices(_) => {
                Ok(self.in_line(frame)?.map(alone).into_iter().collect())
            }
        }
    }

    /// What a frame is that can stand in a line of text, if there is anything of it.
    pub(crate) fn in_line(&mut self, frame: &Frame<'a>) -> Result<Option<InlineKind>, Error> {
        let is_wide = self.formats.version.is_wide();
        Ok(match &frame.what {
            Content::Picture(data) => {
                let [_, _, width, height] = frame.sides;
                self.picture(data, [width.into(), height.into()])?
            }
            Content::Tick(letters) => {
                self.lose(What::Field, How::Replaced);
                let words = self.plain_text(letters, is_wide);
                Some(InlineKind::Text(format!("{BOX} {words}").trim_end().to_owned()))
            }
            Content::Choices(choices) => {
                self.lose(What::Field, How::Replaced);
                let letters: Vec<u16> = if is_wide {
                    words(choices).take_while(|&unit| unit != 0).collect()
                } else {
                    choices.iter().map(|&byte| byte.into()).take_while(|&unit| unit != 0).collect()
                };
                let text = self.plain_text(&letters, is_wide);
                (!letters.is_empty()).then_some(InlineKind::Text(text))
            }
            _ => None,
        })
    }

    /// Puts a picture in the document that is so wide and high there. None if it is of no known kind, or not in the file.
    fn picture(&mut self, data: &[u8], sides: [i64; 2]) -> Result<Option<InlineKind>, Error> {
        let Some((kind, own)) = PictureKind::in_file(data, "") else {
            self.lose(What::Picture, How::Dropped);
            return Ok(None);
        };
        self.budget.memory(own.len() + size_of::<Picture>())?;
        self.document.pictures.push(Picture { kind, data: own.into() });
        let id = PictureId(self.document.pictures.len() as u32 - 1);
        let side = |side: i64| Some(self.formats.length(side)).filter(|&side| side > Length::ZERO);
        let [width, height] = sides.map(side);
        Ok(Some(InlineKind::Picture(PlacedPicture { width, height, ..PlacedPicture::new(id) })))
    }
}
