//! From a file of 1st Word to a document.

use std::collections::{HashMap, VecDeque};

use docmeleon_core::{Budget, Error, How, Length, Limits, Losses, Place, What};
use docmeleon_text::{
    Block, Document, Field, FieldKind, InlineKind, Note, Page, ParaProps, Paragraph, Section, Sides, TabKind,
    TabStop,
};

use crate::file::{self, File, Line, Ruler, number};
use crate::lines::{Cell, Item, Letters, TextLine};
use crate::paragraphs::{Around, Inlines, Maker};

/// A file does not say how wide its paper is. This is the paper that goes with a height of 11 or 12 inches.
const PAPER: Length = Length::points(612);
const MILLIMETRE: i64 = Length::PER_INCH * 10 / 254;
/// How wide A4 is, whose height is that of 70 lines.
const A4: (u16, Length) = (140, Length::from_smallest(210 * MILLIMETRE));
/// What no printer prints at each side.
const EDGE: Length = Length::points(18);
/// No page is wider than 22 inches.
const WIDEST: Length = Length::points(1584);

/// Reads the document in a file, and says what of it the document does not have.
pub fn read(file: &File<'_>, limits: &Limits) -> Result<(Document, Losses), Error> {
    let mut budget = Budget::new(limits);
    let survey = Survey::of(file, &mut budget)?;
    let page = survey.page();
    let width = page.width - page.margins.left - page.margins.right;
    let maker = Maker::new(&survey.main, survey.is_justified, width);
    let mut reader = Reader {
        maker,
        is_acorn: file.is_of_acorn(),
        budget,
        losses: Losses::new(),
        look: 0,
        ruler: Ruler::default(),
        note_ruler: None,
        without_text: survey.marks,
        marks: Vec::new(),
        texts: HashMap::new(),
        section: Section { page, ..Section::default() },
    };
    let blocks = reader.text(file, &survey.main)?;
    let mut section = reader.section;
    section.blocks = blocks;
    let mut document = Document {
        default_tab: Some(survey.main.pitch.letters(5)),
        sections: vec![section],
        ..Document::default()
    };
    for number in reader.marks {
        let blocks = reader.texts.get_mut(&number).and_then(VecDeque::pop_front);
        if blocks.is_none() {
            reader.losses.add(What::Note, How::Dropped, Place::Document);
        }
        document.notes.push(Note { blocks: blocks.unwrap_or_default(), ..Note::default() });
    }
    document.default_chars = reader.maker.chars;
    document.default_paras = reader.maker.paras;
    Ok((document, reader.losses))
}

/// What has to be known of the whole of a file before its first paragraph is made.
struct Survey {
    page: file::Page,
    /// The ruler that most lines have.
    main: Ruler,
    /// The widest of the rulers, and the longest line.
    ruler: Length,
    line: Length,
    is_justified: bool,
    /// How often a text has the mark of a footnote.
    marks: HashMap<u32, usize>,
}

impl Survey {
    fn of(file: &File<'_>, budget: &mut Budget) -> Result<Survey, Error> {
        budget.work(file.data().len())?;
        let mut rulers = vec![(Ruler::default(), 0)];
        let mut known = HashMap::from([(Ruler::default(), 0)]);
        let mut now = 0;
        let mut survey = Survey {
            page: file::Page::USUAL,
            main: Ruler::default(),
            ruler: Length::ZERO,
            line: Length::ZERO,
            is_justified: false,
            marks: HashMap::new(),
        };
        let mut unheard = Losses::new();
        let mut letters = Letters { is_acorn: false, look: 0, losses: &mut unheard };
        let mut widest = 0;
        let mut is_note = false;
        let (mut filled, mut soft) = (0, 0);
        for (place, line) in file.lines() {
            match line {
                Line::Page(digits) if place == 0 => survey.page = file::Page::of(digits),
                Line::Ruler(ruler) => {
                    if let Some(ruler) = Ruler::of(ruler) {
                        now = match known.get(&ruler) {
                            Some(&at) => at,
                            None => {
                                budget.memory(2 * size_of::<Ruler>() + 8 * ruler.tabs.len())?;
                                known.insert(ruler.clone(), rulers.len());
                                rulers.push((ruler, 0));
                                rulers.len() - 1
                            }
                        };
                    }
                }
                Line::Note(_) => is_note = true,
                Line::NoteEnd => is_note = false,
                Line::Text(bytes) if !is_note => {
                    pay_for(bytes, &mut widest, budget)?;
                    let line = letters.line(bytes, place);
                    if line.is_blank() {
                        continue;
                    }
                    let (ruler, count) = &mut rulers[now];
                    *count += 1;
                    filled += usize::from(line.is_filled());
                    soft += usize::from(line.is_soft);
                    survey.line = survey.line.max(ruler.pitch.letters(line.end()));
                    for cell in &line.cells {
                        if let Item::Note(number) = cell.item {
                            budget.memory(size_of::<(u32, usize)>())?;
                            *survey.marks.entry(number).or_insert(0) += 1;
                        }
                    }
                }
                _ => {}
            }
        }
        // Of lines that end below each other, few do so by chance.
        survey.is_justified = filled * 2 > soft;
        let used = rulers.iter().filter(|(_, count)| *count > 0);
        survey.ruler = used.map(|(ruler, _)| ruler.pitch.letters(ruler.width)).max().unwrap_or(Length::ZERO);
        // The first of those that have most lines; if there is no text, the last one.
        let most = rulers.iter().map(|(_, count)| *count).max().unwrap_or(0);
        let at = if most == 0 {
            rulers.len() - 1
        } else {
            rulers.iter().position(|(_, n)| *n == most).unwrap_or(0)
        };
        survey.main = rulers.swap_remove(at).0;
        Ok(survey)
    }

    fn page(&self) -> Page {
        let half_lines = |count: u16| Length::points(6 * i64::from(count));
        let file::Page { paper, top, head, foot, bottom } = self.page;
        let (height, width) = if paper == A4.0 {
            (Length::from_smallest(297 * MILLIMETRE), A4.1)
        } else {
            (half_lines(paper), PAPER)
        };
        let ruler = self.ruler.max(self.main.pitch.letters(self.main.width));
        let width = width.max(ruler + EDGE + EDGE).min(WIDEST);
        // Lines that are longer than their ruler says are as long on paper, as far as that goes.
        let text = ruler.max(self.line).min(width - EDGE - EDGE);
        // What the ruler says is in the middle, unless they need the room.
        let left = (width - ruler).scaled(1, 2).min(width - EDGE - text).max(EDGE);
        let margins = Sides {
            top: half_lines(top + head),
            bottom: half_lines(foot + bottom),
            left,
            right: width - left - text,
        };
        Page {
            width,
            height,
            margins,
            header: half_lines(top),
            footer: half_lines(bottom),
            ..Page::default()
        }
    }
}

/// The room for the things on a line: only a line that is longer than those before it needs more.
fn pay_for(line: &[u8], widest: &mut usize, budget: &mut Budget) -> Result<(), Error> {
    if line.len() > *widest {
        budget.memory((line.len() - *widest) * size_of::<Cell>())?;
        *widest = line.len();
    }
    Ok(())
}

struct Reader {
    maker: Maker,
    is_acorn: bool,
    budget: Budget,
    losses: Losses,
    /// The look of the last letter.
    look: u8,
    ruler: Ruler,
    note_ruler: Option<Ruler>,
    /// Marks of footnotes whose text did not come yet, with how many there are of each.
    without_text: HashMap<u32, usize>,
    /// The numbers of the marks, in the order of the notes.
    marks: Vec<u32>,
    texts: HashMap<u32, VecDeque<Vec<Block>>>,
    section: Section,
}

/// A text that is being read: the main one or that of a footnote.
#[derive(Default)]
struct Flow {
    blocks: Vec<Block>,
    /// The lines since the last one without text.
    lines: Vec<TextLine>,
    /// How many lines there were, and up to which one they stay on one page.
    count: usize,
    keep: usize,
    /// The number of the footnote, if it is one.
    note: Option<u32>,
}

impl Reader {
    fn text(&mut self, file: &File<'_>, main: &Ruler) -> Result<Vec<Block>, Error> {
        self.budget.work(file.data().len())?;
        let mut flow = Flow::default();
        // The main text while a footnote is read.
        let mut outer = None;
        for (place, line) in file.lines() {
            let here = Place::Byte(place as u64);
            match line {
                Line::Page(_) if place == 0 => {}
                Line::Header(band) => self.section.headers.other = self.band(band, place, main)?,
                Line::Footer(band) => self.section.footers.other = self.band(band, place, main)?,
                Line::Ruler(ruler) => {
                    self.finish(&mut flow)?;
                    match Ruler::of(ruler) {
                        Some(ruler) => self.ruler = ruler,
                        None => self.losses.add(What::Damage, How::Dropped, here),
                    }
                }
                Line::NoteRuler(ruler) => self.note_ruler = Ruler::of(ruler),
                Line::NoteForm => {}
                Line::Picture => self.losses.add(What::Picture, How::Dropped, here),
                Line::Note(said) => {
                    self.end_note(&mut flow, &mut outer)?;
                    let digits = said.iter().take_while(|byte| byte.is_ascii_digit()).count();
                    let number = number(&said[..digits]).unwrap_or(0);
                    match self.without_text.get_mut(&number) {
                        Some(count) if *count > 0 => *count -= 1,
                        // It has no mark: it gets one here.
                        _ => self.mark(number, &mut flow),
                    }
                    outer =
                        Some(std::mem::replace(&mut flow, Flow { note: Some(number), ..Flow::default() }));
                }
                Line::NoteEnd => self.end_note(&mut flow, &mut outer)?,
                Line::Page(_) | Line::Other => self.losses.add(What::Unknown, How::Dropped, here),
                Line::Text(bytes) => self.line(bytes, place, &mut flow)?,
            }
        }
        self.end_note(&mut flow, &mut outer)?;
        self.finish(&mut flow)?;
        Ok(flow.blocks)
    }

    fn line(&mut self, bytes: &[u8], place: usize, flow: &mut Flow) -> Result<(), Error> {
        flow.count += 1;
        if let Some(last) = flow.lines.last_mut().filter(|_| TextLine::is_between(bytes)) {
            last.spacing = last.spacing.saturating_add(1).min(9);
            last.is_tied = flow.count < flow.keep;
            return Ok(());
        }
        self.budget.memory(size_of::<TextLine>() + bytes.len() * size_of::<Cell>())?;
        let mut letters = Letters { is_acorn: self.is_acorn, look: self.look, losses: &mut self.losses };
        let mut line = letters.line(bytes, place);
        self.look = letters.look;
        if flow.note.is_some() {
            let before = line.cells.len();
            line.cells.retain(|cell| !matches!(cell.item, Item::Note(_)));
            for _ in line.cells.len()..before {
                self.losses.add(What::Note, How::Dropped, Place::Byte(place as u64));
            }
        }
        if line.keep > 0 {
            flow.keep = flow.keep.max(flow.count - 1 + line.keep);
        }
        line.is_tied = flow.count < flow.keep;
        if line.is_blank() {
            self.finish(flow)?;
            let paragraph =
                self.around(flow, |maker, around, budget| maker.paragraph(&[line], around, budget))?;
            flow.blocks.push(Block::Paragraph(paragraph));
        } else {
            flow.lines.push(line);
        }
        Ok(())
    }

    /// Makes something of lines with what holds now.
    fn around<T>(
        &mut self,
        flow: &Flow,
        make: impl FnOnce(&Maker, &mut Around<'_>, &mut Budget) -> Result<T, Error>,
    ) -> Result<T, Error> {
        let is_note = flow.note.is_some();
        let ruler = self.note_ruler.as_ref().filter(|_| is_note).unwrap_or(&self.ruler);
        let is_note = is_note && flow.blocks.is_empty();
        let mut around = Around { ruler, is_note, marks: &mut self.marks };
        make(&self.maker, &mut around, &mut self.budget)
    }

    /// Makes paragraphs of the lines that were read.
    fn finish(&mut self, flow: &mut Flow) -> Result<(), Error> {
        let lines = std::mem::take(&mut flow.lines);
        let mut blocks = Vec::new();
        self.around(flow, |maker, around, budget| {
            maker.paragraphs(&lines, around, budget, |paragraph| blocks.push(Block::Paragraph(paragraph)))
        })?;
        flow.blocks.append(&mut blocks);
        Ok(())
    }

    /// Puts the mark of a footnote behind what was read last.
    fn mark(&mut self, number: u32, flow: &mut Flow) {
        if flow.lines.is_empty() {
            flow.lines.push(TextLine { spacing: 1, ..TextLine::default() });
        }
        if let Some(line) = flow.lines.last_mut() {
            let end = line.end();
            line.cells.push(Cell { item: Item::Note(number), from: end, to: end, look: crate::lines::SUPER });
        }
    }

    /// Ends a footnote if one is being read, and goes on with the main text.
    fn end_note(&mut self, flow: &mut Flow, outer: &mut Option<Flow>) -> Result<(), Error> {
        let Some(main) = outer.take() else { return Ok(()) };
        self.finish(flow)?;
        let mut note = std::mem::replace(flow, main);
        let is_blank =
            |block: &mut Block| matches!(block, Block::Paragraph(paragraph) if paragraph.is_empty());
        while note.blocks.pop_if(is_blank).is_some() {}
        self.texts.entry(note.note.unwrap_or(0)).or_default().push_back(note.blocks);
        Ok(())
    }

    /// A header or a footer: what stands at the left, in the middle and at the right.
    fn band(&mut self, band: &[u8], place: usize, main: &Ruler) -> Result<Option<Vec<Block>>, Error> {
        let mut letters = Letters { is_acorn: self.is_acorn, look: 0, losses: &mut self.losses };
        let mut inlines = Inlines { all: Vec::new(), look: None, maker: &self.maker, pitch: main.pitch };
        let mut tabs = 0;
        for (n, part) in band.split(|&byte| byte == 0x1f).take(3).enumerate() {
            self.budget.memory(part.len() * size_of::<Cell>())?;
            let line = letters.line(part, place);
            while !line.is_blank() && tabs < n {
                inlines.kind(InlineKind::Tab, 0, &mut self.budget)?;
                tabs += 1;
            }
            for cell in line.cells {
                match cell.item {
                    Item::Letter('#') => {
                        let number = Field { kind: FieldKind::PageNumber, result: Vec::new() };
                        inlines.kind(InlineKind::Field(number), cell.look, &mut self.budget)?;
                    }
                    Item::Letter(letter) => inlines.letter(letter, cell.look, &mut self.budget)?,
                    Item::Note(_) | Item::Hyphen => {}
                    Item::Fixed | Item::Space | Item::Tab => {
                        inlines.letter(' ', cell.look, &mut self.budget)?
                    }
                }
            }
        }
        if inlines.all.is_empty() {
            return Ok(None);
        }
        let right = main.pitch.letters(main.width);
        let middle = TabStop { position: right.scaled(1, 2), kind: TabKind::Center, ..TabStop::default() };
        let right = TabStop { position: right, kind: TabKind::Right, ..TabStop::default() };
        let props = ParaProps { tabs: Some(vec![middle, right]), ..ParaProps::default() };
        Ok(Some(vec![Block::Paragraph(Paragraph { props, inlines: inlines.all, ..Paragraph::default() })]))
    }
}
