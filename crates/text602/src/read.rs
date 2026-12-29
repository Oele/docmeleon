//! From a file of Text602 to a document.

use docmeleon_core::{Budget, Error, How, Length, Limits, Losses, Place, What};
use docmeleon_text::{Bands, Block, Document, Paragraph, Section, SectionStart};

use crate::file::{Command, File, Line};
use crate::letters::Set;
use crate::lines::{Cell, Letters, TextLine};
use crate::pages::{EDGE, Sheet, columns};
use crate::paragraphs::{Also, Maker, Settings, USUAL_HEIGHT};

/// Reads the document in a file, and says what of it the document does not have.
pub fn read(file: &File<'_>, limits: &Limits) -> Result<(Document, Losses), Error> {
    let mut budget = Budget::new(limits);
    let survey = Survey::of(file, &mut budget)?;
    let page = survey.sheet.page(survey.settings.left, survey.settings.right, [0; 2]);
    let free = (page.margins.right - EDGE).max(Length::ZERO);
    let maker = Maker::new(&survey.settings, survey.is_justified, free);
    let mut losses = Losses::new();
    if file.has_more() {
        losses.add(What::Damage, How::Dropped, Place::Document);
    }
    let mut reader = Reader {
        document: Document {
            default_chars: maker.chars.clone(),
            default_paras: maker.paras.clone(),
            default_tab: Some(columns(5)),
            ..Document::default()
        },
        budget,
        losses,
        maker,
        main: survey.settings,
        letters: Letters { set: survey.set, look: 0 },
        settings: Settings::default(),
        now: Pages::default(),
        section: None,
        blocks: Vec::new(),
        lines: Vec::new(),
        place: 0,
        starts_page: false,
        on_page: 0,
        is_chapter: false,
        together: 0,
    };
    reader.text(file)?;
    Ok((reader.document, reader.losses))
}

/// What has to be known of the whole of a file before its first paragraph is made.
struct Survey {
    set: Set,
    /// What holds for the first line of text.
    settings: Settings,
    sheet: Sheet,
    /// Whether the program filled the lines of paragraphs.
    is_justified: bool,
}

impl Survey {
    fn of(file: &File<'_>, budget: &mut Budget) -> Result<Survey, Error> {
        budget.work(file.data().len())?;
        let mut unheard = Losses::new();
        let mut letters = Letters::default();
        let (mut now, mut sheet) = (Settings::default(), Sheet::default());
        let mut first = None;
        let [mut full, mut soft] = [0_usize; 2];
        let mut widest = 0;
        for Line { place, bytes, is_soft } in file.lines() {
            match letters.command(bytes) {
                Some(Command::Set(number)) => letters.set = number.and_then(Set::of).unwrap_or(letters.set),
                Some(command) => _ = now.take(command, budget)? || sheet.take(command),
                None => {
                    pay_for(bytes, &mut widest, budget)?;
                    let line = letters.line(bytes, is_soft, place, &mut unheard);
                    if line.is_blank() {
                        continue;
                    }
                    if first.is_none() {
                        first = Some((now.clone(), sheet));
                    }
                    soft += usize::from(is_soft);
                    full += usize::from(is_soft && line.end() == now.right && line.has_doubled());
                }
            }
        }
        // Few lines are filled by chance; not all of those that are have more than one space somewhere.
        let (settings, sheet) = first.unwrap_or((now, sheet));
        Ok(Survey { set: letters.set, settings, sheet, is_justified: full * 3 > soft })
    }
}

/// The room for the letters of a line: only one that is longer than those before it needs more.
fn pay_for(line: &[u8], widest: &mut usize, budget: &mut Budget) -> Result<(), Error> {
    if line.len() > *widest {
        budget.memory((line.len() - *widest) * 2 * size_of::<Cell>())?;
        *widest = line.len();
    }
    Ok(())
}

/// No line has more letters.
const MOST_COLUMNS: u32 = 250;

impl Settings {
    /// Takes what a command says of lines. `false` if it says something else.
    fn take(&mut self, command: Command<'_>, budget: &mut Budget) -> Result<bool, Error> {
        match command {
            Command::Left(column) => {
                self.left = column.unwrap_or(1).clamp(1, MOST_COLUMNS) - 1;
                self.right = self.right.max(self.left + 1);
            }
            Command::Right(Some(column)) => self.right = column.clamp(self.left + 1, MOST_COLUMNS + 1),
            Command::LineHeight(height) => {
                self.height = height.filter(|&height| height > 0).unwrap_or(USUAL_HEIGHT)
            }
            Command::Tabs(ruler) => {
                let ruler = &ruler[..ruler.len().min(MOST_COLUMNS as usize)];
                budget.memory(size_of::<u32>() * ruler.len())?;
                let stops = ruler.iter().zip(0..).filter(|(byte, _)| **byte == b'T');
                self.tabs = stops.map(|(_, column)| column).collect();
            }
            _ => return Ok(false),
        }
        Ok(true)
    }
}

/// What is said of the pages from a place on.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Pages {
    sheet: Sheet,
    header: Option<Vec<Block>>,
    footer: Option<Vec<Block>>,
    /// The number that the page gets.
    number: Option<u32>,
}

struct Reader {
    document: Document,
    budget: Budget,
    losses: Losses,
    maker: Maker,
    /// What held for the first line of text.
    main: Settings,
    letters: Letters,
    settings: Settings,
    now: Pages,
    /// How the pages of this section are. There is none before the first text.
    section: Option<Pages>,
    blocks: Vec<Block>,
    /// The lines of the paragraph that is being read, and where in the file it begins.
    lines: Vec<TextLine>,
    place: usize,
    /// A new page starts with the next line.
    starts_page: bool,
    /// How much was put on this page, in twelfths of an inch.
    on_page: u32,
    /// The next line is the name of a chapter.
    is_chapter: bool,
    /// So many of the next lines are on one page.
    together: u32,
}

impl Reader {
    fn lose(&mut self, what: What, how: How, place: usize) {
        self.losses.add(what, how, Place::Byte(place as u64));
    }

    fn text(&mut self, file: &File<'_>) -> Result<(), Error> {
        self.budget.work(2 * file.data().len())?;
        for Line { place, bytes, is_soft } in file.lines() {
            if let Some(command) = self.letters.command(bytes) {
                self.finish()?;
                self.command(command, place)?;
                continue;
            }
            self.budget.memory(size_of::<TextLine>() + bytes.len() * size_of::<Cell>())?;
            let line = self.letters.line(bytes, is_soft, place, &mut self.losses);
            let goes_on = self
                .lines
                .last()
                .is_some_and(|last| last.goes_on(&line, self.lines.len() == 1, self.settings.right));
            if !goes_on {
                self.finish()?;
                self.begin()?;
                self.place = place;
            }
            self.lines.push(line);
            self.on_page = self.on_page.saturating_add(12 / self.settings.height.clamp(1, 12));
        }
        self.finish()?;
        if self.section.is_none() {
            self.begin()?;
            self.blocks.push(Block::Paragraph(Paragraph::default()));
        } else if self.section.as_ref() != Some(&self.now) {
            // Said after the last text, for pages that did not come.
            let is_same = |a: &Pages, b: &Pages| (&a.header, &a.footer) == (&b.header, &b.footer);
            if self.section.as_ref().is_some_and(|section| !is_same(section, &self.now)) {
                self.lose(What::Header, How::Dropped, file.data().len());
            }
        }
        self.end_section()
    }

    /// Before a paragraph: a new section if the pages are others from here on.
    fn begin(&mut self) -> Result<(), Error> {
        if self.section.is_none() || self.starts_page && self.section.as_ref() != Some(&self.now) {
            if self.section.is_some() {
                self.end_section()?;
            }
            self.starts_page = false;
            self.on_page = 0;
            self.section = Some(self.now.clone());
        }
        Ok(())
    }

    fn end_section(&mut self) -> Result<(), Error> {
        let Some(pages) = self.section.take() else { return Ok(()) };
        // The number holds for one section; the next one counts on.
        if self.now.number == pages.number {
            self.now.number = None;
        }
        let count = |band: &Option<Vec<Block>>| band.as_ref().map_or(0, Vec::len);
        let page =
            pages.sheet.page(self.main.left, self.main.right, [count(&pages.header), count(&pages.footer)]);
        self.budget.memory(size_of::<Section>())?;
        self.document.sections.push(Section {
            start: SectionStart::Page,
            page,
            first_page: pages.number.filter(|&number| number != 1 || !self.document.sections.is_empty()),
            headers: Bands { other: pages.header, ..Bands::default() },
            footers: Bands { other: pages.footer, ..Bands::default() },
            blocks: std::mem::take(&mut self.blocks),
            ..Section::default()
        });
        Ok(())
    }

    /// Makes a paragraph of the lines that were read.
    fn finish(&mut self) -> Result<(), Error> {
        if self.lines.is_empty() {
            return Ok(());
        }
        let lines = std::mem::take(&mut self.lines);
        let is_blank = lines.iter().all(TextLine::is_blank);
        self.together = self.together.saturating_sub(lines.len() as u32);
        let also =
            Also { is_chapter: self.is_chapter && !is_blank, is_tied: self.together > 0, is_band: false };
        self.is_chapter &= is_blank;
        let around = (&mut self.budget, &mut self.losses, self.place);
        let mut paragraph = self.maker.paragraph(&lines, &self.settings, also, around)?;
        if std::mem::take(&mut self.starts_page) {
            paragraph.props.page_break_before = Some(true);
            self.on_page = 0;
        }
        self.blocks.push(Block::Paragraph(paragraph));
        Ok(())
    }

    fn command(&mut self, command: Command<'_>, place: usize) -> Result<(), Error> {
        if self.settings.take(command, &mut self.budget)? || self.now.sheet.take(command) {
            return Ok(());
        }
        match command {
            Command::Set(number) => match number.and_then(Set::of) {
                Some(set) => self.letters.set = set,
                None => self.lose(What::Character, How::Replaced, place),
            },
            Command::Header(text) => {
                self.now.header = self.band(text, place)?;
                // It is printed before the text of its page.
                if let Some(section) = self.section.as_mut().filter(|_| self.on_page == 0) {
                    section.header.clone_from(&self.now.header);
                }
            }
            Command::Footer(text) => {
                self.now.footer = self.band(text, place)?;
                let is_first = self.is_first_page();
                if let Some(section) = self.section.as_mut().filter(|_| is_first) {
                    section.footer.clone_from(&self.now.footer);
                }
            }
            Command::Number(number) => {
                self.now.number = number;
                let is_first = self.is_first_page();
                if let Some(section) = self.section.as_mut().filter(|_| is_first) {
                    section.number = number;
                }
            }
            Command::NewPage => {
                if self.starts_page {
                    // A page with nothing on it.
                    self.begin()?;
                    self.lines.push(TextLine::default());
                    self.finish()?;
                }
                // Before the first text it starts one that is there anyway.
                self.starts_page = self.section.is_some();
            }
            Command::Together(lines) => self.together = self.together.max(lines.unwrap_or(0)),
            Command::Chapter => self.is_chapter = true,
            Command::Index => self.lose(What::Field, How::Dropped, place),
            // What is left was taken above.
            _ => {}
        }
        Ok(())
    }

    /// Whether what comes now is still on the first page of the section.
    fn is_first_page(&self) -> bool {
        let is_new =
            |block: &Block| matches!(block, Block::Paragraph(p) if p.props.page_break_before == Some(true));
        !self.starts_page && self.on_page <= 2 * self.now.sheet.room() && !self.blocks.iter().any(is_new)
    }

    /// A header or a footer.
    fn band(&mut self, text: &[u8], place: usize) -> Result<Option<Vec<Block>>, Error> {
        self.budget.memory(text.len() * (size_of::<Cell>() + size_of::<TextLine>()))?;
        let mut letters = Letters { look: 0, ..self.letters };
        let lines = letters.band(text, place, &mut self.losses);
        if lines.iter().all(TextLine::is_blank) {
            return Ok(None);
        }
        let settings = Settings { height: USUAL_HEIGHT, ..self.main.clone() };
        let also = Also { is_band: true, ..Also::default() };
        let mut blocks = Vec::new();
        for line in lines {
            let around = (&mut self.budget, &mut self.losses, place);
            blocks.push(Block::Paragraph(self.maker.paragraph(&[line], &settings, also, around)?));
        }
        Ok(Some(blocks))
    }
}
