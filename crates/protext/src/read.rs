//! From the parts of a file to a document.

use std::collections::BTreeMap;
use std::sync::Arc;

use docmeleon_core::{Budget, Error, How, Length, Limits, Losses, Place, What};
use docmeleon_text::{
    Bands, Block, Break, Columns, Document, Inline, InlineKind, LineSpacing, Note, NoteId, NoteKind,
    NumberKind, Page, ParaProps, Paragraph, Section, SectionStart, Style, StyleId, StyleKind, TabLeader,
};

use crate::commands::{Command, Measure, Ruler, USUAL_STOP, measure, number, roman, switch};
use crate::file::{File, Line, Parts};
use crate::letters::{Letters, Sign};
use crate::looks::{self, DOUBLE, ENLARGED, Look, PROPORTIONAL_ON, Sort};
use crate::pages::{Grid, Sheet};
use crate::paragraphs::{Also, Cell, INDENT, Known, Maker, NUMBER, PAGE_END, Settings, TAB, TextLine};

/// Six lines go to an inch if a file says nothing else.
const LINE: Length = Length::points(12);
/// What the ruler has that the program draws at the start.
const USUAL_RIGHT: u32 = 70;

/// Reads the document in a file, and says what of it the document does not have.
pub fn read(file: &File<'_>, limits: &Limits) -> Result<(Document, Losses), Error> {
    let mut budget = Budget::new(limits);
    budget.work(8 * file.len())?;
    let parts = file.parts();
    let letters = Letters::of(&parts);
    let survey = Survey::of(&parts, letters);
    let grid = Grid {
        line: survey.line,
        column: looks::width(if parts.has_head { 0 } else { most(&survey.pitches) }),
    };
    let look = Look { codes: if survey.is_proportional { PROPORTIONAL_ON } else { 0 }, style: 0 };
    let plain = looks::props(look, None);
    let paras = ParaProps {
        line_spacing: Some(LineSpacing::Exactly(survey.line.scaled(survey.spacing, 1000))),
        widow_control: Some(survey.has_widows),
        ..ParaProps::default()
    };
    let mut losses = Losses::new();
    if !parts.is_whole {
        losses.add(What::Damage, How::Dropped, Place::Document);
    }
    if parts.unknown > 0 {
        losses.add(What::Unknown, How::Dropped, Place::Document);
    }
    if survey.is_proportional {
        losses.add(What::Font, How::Approximated, Place::Document);
    }
    let mut reader = Reader {
        document: Document {
            default_chars: plain.clone(),
            default_paras: paras.clone(),
            default_tab: Some(grid.column.scaled(if parts.has_head { 5 } else { USUAL_STOP.into() }, 1)),
            ..Document::default()
        },
        budget,
        losses,
        letters,
        maker: Maker::new(grid, plain, paras),
        settings: Settings {
            ruler: Arc::new(Ruler::usual()),
            line: survey.line,
            spacing: 1000,
            is_justified: survey.is_justified,
            leader: TabLeader::None,
            has_widows: false,
        },
        now: Pages {
            sheet: parts.paper.as_ref().map(Sheet::of).unwrap_or_default(),
            columns: Columns::default(),
            number: None,
            kind: NumberKind::Decimal,
        },
        bands: Arc::default(),
        band_ruler: None,
        section: None,
        start: SectionStart::Page,
        blocks: Vec::new(),
        lines: Vec::new(),
        look: Look::default(),
        is_proportional: survey.is_proportional,
        style: 0,
        starts_page: false,
        together: 0,
        note: None,
        is_endnote: false,
        is_setting: true,
        place: 0,
    };
    reader.maker.usual = survey.usual;
    reader.maker.main = survey.right;
    reader.styles(&parts)?;
    reader.all_settings(&parts)?;
    reader.text(&parts)?;
    Ok((reader.document, reader.losses))
}

/// The place of the largest number, the first one if there are more.
fn most(counts: &[usize]) -> usize {
    (0..counts.len()).rev().max_by_key(|&at| counts[at]).unwrap_or(0)
}

/// What has to be known of the whole of a file before its first paragraph is made.
struct Survey {
    /// Whether the program filled the lines of paragraphs.
    is_justified: bool,
    /// Whether the letters of most of the text are not as wide as each other.
    is_proportional: bool,
    /// How high lines are, how far they are apart and whether single ones stay alone, at the first line of text.
    line: Length,
    spacing: i64,
    has_widows: bool,
    /// How many letters go on a line where nothing is said, and on most lines.
    usual: u32,
    right: u32,
    /// How many letters there are of each width.
    pitches: [usize; 3],
}

/// The lines that a survey has seen.
#[derive(Default)]
struct Seen {
    /// Those that the program ended, those of them that it filled, and those that have more letters than there is room.
    soft: usize,
    full: usize,
    over: usize,
    /// Where no ruler was before them: how many the program ended, and their longest; how many others are long and too long,
    /// and the longest of the first.
    unsaid: usize,
    widest: usize,
    long: usize,
    too_long: usize,
    longest: usize,
}

/// No writer makes lines by hand that are longer.
const MOST_BY_HAND: usize = 90;

impl Survey {
    fn of(parts: &Parts<'_>, letters: Letters) -> Survey {
        let mut survey = Survey {
            is_justified: false,
            is_proportional: false,
            line: LINE,
            spacing: 1000,
            has_widows: false,
            usual: USUAL_RIGHT,
            right: USUAL_RIGHT,
            pitches: [0; 3],
        };
        let mut rights = vec![0_usize; 300];
        let mut seen = Seen::default();
        let mut right = None;
        let mut look = Look::default();
        let mut has_text = false;
        let all = parts.settings.lines().chain(parts.text.lines());
        for Line { bytes, is_soft, place } in all {
            match Command::of(bytes) {
                Some(Command::Ruler(ruler)) => right = Ruler::of(ruler).right,
                Some(Command::Named(name, rest)) if !has_text => match &name {
                    b"OC" => survey.line = line_height(rest).unwrap_or(survey.line),
                    b"LS" => survey.spacing = spacing(rest).unwrap_or(survey.spacing),
                    b"WO" => survey.has_widows = switch(rest).unwrap_or(survey.has_widows),
                    _ => {}
                },
                Some(_) => {}
                None if place < parts.text.place => {}
                None => {
                    let [mut count, mut filling, mut spaces] = [0_usize; 3];
                    let mut is_plain = true;
                    for (_, sign) in letters.signs(bytes) {
                        match sign {
                            Sign::Letter(letter) => {
                                count += 1;
                                spaces = if letter == ' ' { spaces + 1 } else { 0 };
                                survey.pitches[look.pitch()] += 1;
                            }
                            Sign::Look(code) => look.take(code),
                            Sign::SoftSpace => filling += 1,
                            Sign::Style(number) => look.style = number + 1,
                            Sign::NoStyle => look.style = 0,
                            Sign::Tab | Sign::IndentTab => is_plain = false,
                            _ => {}
                        }
                        is_plain &= look.style == 0 && look.pitch() == 0;
                    }
                    has_text |= count > 0;
                    rights[right.unwrap_or(0) as usize % 300] += count;
                    let width = count - spaces;
                    seen.soft += usize::from(is_soft);
                    seen.full += usize::from(is_soft && filling > 0);
                    if is_plain {
                        let room = right.unwrap_or(USUAL_RIGHT) as usize;
                        seen.over += usize::from(is_soft && width > room);
                        if right.is_none() {
                            seen.take(width, filling, is_soft);
                        }
                    }
                }
            }
        }
        // Not every line needs more spaces to be full.
        survey.is_justified = seen.full * 3 > seen.soft;
        survey.is_proportional = seen.over > 2 && seen.over * 2 > seen.soft;
        survey.usual = seen.usual();
        survey.right = match most(&rights) {
            0 => survey.usual,
            right => right as u32,
        };
        survey
    }
}

impl Seen {
    fn take(&mut self, width: usize, filling: usize, is_soft: bool) {
        let width = width + filling;
        if is_soft {
            self.unsaid += 1;
            self.widest = self.widest.max(width);
        } else if width > MOST_BY_HAND {
            self.too_long += 1;
        } else if width > USUAL_RIGHT as usize {
            self.long += 1;
            self.longest = self.longest.max(width);
        }
    }

    /// Where the right margin was. Without a ruler the ends of the lines show it.
    fn usual(&self) -> u32 {
        if self.long > 2 && self.too_long * 8 <= self.long {
            self.longest.max(self.widest).min(250) as u32
        } else if self.unsaid > 4 {
            self.widest.clamp(20, 250) as u32
        } else {
            USUAL_RIGHT
        }
    }
}

/// What printers of the time take for the height of lines: the codes for 8 and for 6 to an inch.
fn line_height(codes: &[u8]) -> Option<Length> {
    let mut numbers = codes.split(|byte| matches!(byte, b' ' | b',')).filter(|part| !part.is_empty());
    match (numbers.next(), numbers.next(), numbers.next()) {
        (Some(b"27"), Some(b"48"), None) => Some(Length::points(9)),
        (Some(b"27"), Some(b"50"), None) => Some(LINE),
        _ => None,
    }
}

fn spacing(text: &[u8]) -> Option<i64> {
    match measure(text)?.0 {
        Measure::Own(amount) => Some(amount).filter(|amount| (200..=20_000).contains(amount)),
        Measure::Length(_) => None,
    }
}

/// How pages are from a place on.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Pages {
    sheet: Sheet,
    columns: Columns,
    /// The number that the page gets.
    number: Option<u32>,
    kind: NumberKind,
}

/// The lines of a header or a footer by their numbers, and where they are in the file.
type BandLines = BTreeMap<u8, (usize, Vec<u8>)>;

/// The headers and the footers.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct AllBands {
    /// Headers and footers; of each those of pages with an odd number, and of the others if these are not the same.
    lines: [(BandLines, Option<BandLines>); 2],
    are_on: [bool; 2],
    styles: [u8; 2],
}

impl AllBands {
    /// How many lines a header or a footer has.
    fn count(&self, which: usize) -> usize {
        if !self.are_on[which] {
            return 0;
        }
        let (odd, even) = &self.lines[which];
        let last = |lines: &BandLines| lines.last_key_value().map_or(0, |(number, _)| usize::from(*number));
        last(odd).max(even.as_ref().map_or(0, last))
    }

    fn len(&self) -> usize {
        let of = |lines: &BandLines| lines.values().map(|line| line.1.len() + 100).sum::<usize>();
        self.lines.iter().map(|(odd, even)| of(odd) + even.as_ref().map_or(0, of)).sum()
    }
}

/// A note that is being read: what was read before it.
struct OpenNote {
    blocks: Vec<Block>,
    look: Look,
}

struct Reader {
    document: Document,
    budget: Budget,
    losses: Losses,
    letters: Letters,
    maker: Maker,
    settings: Settings,
    now: Pages,
    bands: Arc<AllBands>,
    /// The first ruler of the settings, which only headers and footers have.
    band_ruler: Option<Arc<Ruler>>,
    /// How the pages of this section are, and how it starts. There is none before the first text.
    section: Option<(Pages, Arc<AllBands>, SectionStart)>,
    /// How the next one starts.
    start: SectionStart,
    blocks: Vec<Block>,
    /// The lines of the paragraph that is being read.
    lines: Vec<TextLine>,
    look: Look,
    /// Whether text without a style and a code has letters that are not as wide as each other.
    is_proportional: bool,
    /// The style for body text without one.
    style: u8,
    /// A new page starts with the next line.
    starts_page: bool,
    /// So many of the next lines are on one page.
    together: usize,
    note: Option<OpenNote>,
    is_endnote: bool,
    /// Whether these are the settings of the head and not the text.
    is_setting: bool,
    place: usize,
}

impl Reader {
    fn lose(&mut self, what: What, how: How) {
        self.losses.add(what, how, Place::Byte(self.place as u64));
    }

    fn styles(&mut self, parts: &Parts<'_>) -> Result<(), Error> {
        self.maker.styles.resize_with(26, || None);
        for line in parts.styles.lines() {
            self.place = line.place;
            let Some(sort) = Sort::of(line.bytes) else {
                if !line.bytes.trim_ascii().is_empty() {
                    self.lose(What::Style, How::Dropped);
                }
                continue;
            };
            let own = Look { codes: sort.codes, style: 0 };
            if !sort.is_clear || own.is_strange() {
                self.lose(What::CharacterFormat, How::Dropped);
            }
            self.budget.memory(size_of::<Style>() + size_of::<Known>() + 4 * line.bytes.len())?;
            let id = StyleId(self.document.styles.len() as u32);
            let props = looks::props(Look::default(), Some(&sort)).without(&self.maker.chars);
            let name = self.letters.plain(&sort.name);
            let letter = char::from(b'A' + sort.number);
            let has = |name: &str| self.document.styles.iter().any(|style| style.name == name);
            let name = match name.trim() {
                "" => format!("Style {letter}"),
                name if has(name) => format!("{name} ({letter}{})", id.0),
                name => name.into(),
            };
            self.document.styles.push(Style {
                name,
                kind: StyleKind::Character,
                chars: props.clone(),
                ..Style::default()
            });
            let number = usize::from(sort.number);
            self.maker.styles[number] = Some(Known { id, sort, props });
        }
        Ok(())
    }

    /// The settings of the head: first the ruler of headers and footers, at the end that of the text.
    fn all_settings(&mut self, parts: &Parts<'_>) -> Result<(), Error> {
        for line in parts.settings.lines() {
            self.place = line.place;
            match Command::of(line.bytes) {
                Some(Command::Ruler(ruler)) if self.band_ruler.is_none() => {
                    self.budget.memory(4 * line.bytes.len())?;
                    self.band_ruler = Some(Arc::new(Ruler::of(ruler)));
                }
                Some(command) => self.command(command, line)?,
                None if line.bytes.trim_ascii().is_empty() => {}
                None => self.lose(What::Unknown, How::Dropped),
            }
        }
        self.is_setting = false;
        Ok(())
    }

    fn text(&mut self, parts: &Parts<'_>) -> Result<(), Error> {
        for line in parts.text.lines() {
            self.place = line.place;
            if let Some(command) = Command::of(line.bytes) {
                self.finish(Also::default())?;
                self.command(command, line)?;
                continue;
            }
            let read = self.line(line.bytes, line.is_soft, None)?;
            // The program ended the last line of the paragraph, and the end of the paragraph has one for itself.
            if read.is_blank() && !self.lines.is_empty() {
                self.finish(Also::default())?;
            }
            self.begin()?;
            let is_soft = read.is_soft;
            self.lines.push(read);
            if !is_soft {
                self.finish(Also::default())?;
            }
        }
        self.finish(Also::default())?;
        if self.note.is_some() {
            self.end_note()?;
        }
        if self.section.is_none() {
            self.begin()?;
            self.blocks.push(Block::Paragraph(Paragraph::default()));
        } else if let Some((pages, bands, _)) = &self.section
            && (*pages != self.now || *bands != self.bands)
        {
            // Said after the last text, for pages that did not come.
            self.lose(What::Section, How::Dropped);
        }
        self.end_section()
    }

    /// Reads a line. In a header or a footer a sign stands for the number of the page.
    fn line(&mut self, bytes: &[u8], is_soft: bool, band_style: Option<u8>) -> Result<TextLine, Error> {
        self.budget.memory(size_of::<TextLine>() + bytes.len() * size_of::<Cell>())?;
        let mut line = TextLine { cells: Vec::with_capacity(bytes.len()), is_soft, is_parted: false };
        let mut has_soft_space = false;
        let start = self.place;
        for (at, sign) in self.letters.signs(bytes) {
            let mut look = self.look;
            if look.style == 0 {
                look.style = band_style.unwrap_or(self.style);
            }
            if self.maker.style(look).is_none() {
                look.style = 0;
            }
            if self.is_proportional && look.style == 0 {
                look.codes |= PROPORTIONAL_ON;
            }
            let letter = match sign {
                Sign::Letter('%') if band_style.is_some() => NUMBER,
                Sign::Letter(letter) | Sign::Mark(letter) => letter,
                Sign::Tab => TAB,
                Sign::IndentTab => INDENT,
                Sign::PageEnd => PAGE_END,
                Sign::SoftSpace => {
                    has_soft_space = true;
                    continue;
                }
                Sign::SoftHyphen => {
                    line.is_parted = is_soft && at + 2 >= bytes.len();
                    if !line.is_parted {
                        line.cells.push(Cell { letter: '\u{ad}', look });
                    }
                    continue;
                }
                Sign::Block => continue,
                Sign::Look(code) => {
                    self.place = start + at;
                    self.take_look(code);
                    continue;
                }
                Sign::Style(number) => {
                    self.look.style = number + 1;
                    if self.maker.style(self.look).is_none() {
                        self.place = start + at;
                        self.lose(What::Style, How::Dropped);
                    }
                    continue;
                }
                Sign::NoStyle => {
                    self.look.style = 0;
                    continue;
                }
                Sign::Unknown => {
                    self.place = start + at;
                    self.lose(What::Unknown, How::Dropped);
                    continue;
                }
            };
            // What the program put in to fill the line stands beside a space. Without one it was made of the only space.
            if std::mem::take(&mut has_soft_space)
                && letter != ' '
                && line.cells.last().is_some_and(|last| !matches!(last.letter, ' ' | TAB | INDENT))
            {
                line.cells.push(Cell { letter: ' ', look });
            }
            line.cells.push(Cell { letter, look });
        }
        self.place = start;
        Ok(line)
    }

    fn take_look(&mut self, code: u8) {
        let before = self.look;
        self.look.take(code);
        let new = Look { codes: self.look.codes & !before.codes, style: 0 };
        if new.has(ENLARGED | DOUBLE) {
            self.lose(What::CharacterFormat, How::Approximated);
        }
        if new.has(PROPORTIONAL_ON) {
            self.lose(What::Font, How::Approximated);
        }
        if new.is_strange() {
            self.lose(What::CharacterFormat, How::Dropped);
        }
    }

    /// Before a paragraph: a new section if the pages are others from here on.
    fn begin(&mut self) -> Result<(), Error> {
        let is_other = match &self.section {
            None => true,
            Some((pages, bands, _)) => {
                self.start != SectionStart::Page
                    || self.starts_page && (*pages != self.now || *bands != self.bands)
            }
        };
        if is_other && self.lines.is_empty() && self.note.is_none() {
            if self.section.is_some() {
                self.end_section()?;
                self.starts_page = false;
            }
            self.budget.memory(size_of::<Section>())?;
            let start = std::mem::take(&mut self.start);
            let page = self.now.sheet.page(self.width(&self.now), [0; 2], self.maker.grid);
            self.maker.free = free(&page);
            self.section = Some((self.now.clone(), self.bands.clone(), start));
            // The number holds for one page; the next ones count on.
            self.now.number = None;
            if let Some((pages, ..)) = &mut self.section {
                let number = pages.number.take();
                self.document.sections.push(Section { first_page: number, ..Section::default() });
            }
        }
        Ok(())
    }

    fn end_section(&mut self) -> Result<(), Error> {
        let Some((pages, bands, start)) = self.section.take() else { return Ok(()) };
        let page = pages.sheet.page(self.width(&pages), [bands.count(0), bands.count(1)], self.maker.grid);
        let blocks = std::mem::take(&mut self.blocks);
        let [headers, footers] = [self.band(&bands, 0)?, self.band(&bands, 1)?];
        self.document.even_pages_differ |= headers.even.is_some() || footers.even.is_some();
        if let Some(section) = self.document.sections.last_mut() {
            *section = Section {
                start,
                page,
                columns: pages.columns,
                first_page: section.first_page,
                page_numbers: pages.kind,
                headers,
                footers,
                blocks,
                ..Section::default()
            };
        }
        Ok(())
    }

    /// How many letters go on the whole width of a page.
    fn width(&self, pages: &Pages) -> u32 {
        let count = u32::from(pages.columns.count);
        let column = self.maker.grid.column.smallest().max(1);
        let gap = u32::try_from(pages.columns.gap.smallest() / column).unwrap_or(0);
        if count < 2 { self.maker.main } else { (self.maker.main * count + gap * (count - 1)).min(250) }
    }

    /// The header or the footer that pages have.
    fn band(&mut self, bands: &AllBands, which: usize) -> Result<Bands, Error> {
        let count = bands.count(which);
        if count == 0 {
            return Ok(Bands::default());
        }
        let (odd, even) = &bands.lines[which];
        let other = Some(self.band_blocks(odd, count, bands.styles[which])?);
        let even =
            even.as_ref().map(|lines| self.band_blocks(lines, count, bands.styles[which])).transpose()?;
        Ok(Bands { other, even, ..Bands::default() })
    }

    fn band_blocks(&mut self, lines: &BandLines, count: usize, style: u8) -> Result<Vec<Block>, Error> {
        let outside = (self.look, self.settings.clone(), self.place);
        if let Some(ruler) = &self.band_ruler {
            self.settings.ruler = ruler.clone();
        }
        self.settings.is_justified = false;
        self.settings.spacing = 1000;
        let mut blocks = Vec::new();
        for number in 1..=count {
            self.look = Look::default();
            let line = match lines.get(&(number as u8)) {
                Some((place, bytes)) => {
                    self.budget.work(8 * bytes.len())?;
                    self.place = *place;
                    self.line(bytes, false, Some(style))?
                }
                None => TextLine::default(),
            };
            let made = self.maker.paragraph(vec![line], &self.settings, Also::default(), &mut self.budget)?;
            blocks.push(Block::Paragraph(made));
        }
        (self.look, self.settings, self.place) = outside;
        Ok(blocks)
    }

    /// Makes a paragraph of the lines that were read.
    fn finish(&mut self, also: Also) -> Result<(), Error> {
        if self.lines.is_empty() {
            return Ok(());
        }
        let lines = std::mem::take(&mut self.lines);
        self.together = self.together.saturating_sub(lines.len());
        let also = Also { is_tied: self.together > 0, ..also };
        let mut paragraph = self.maker.paragraph(lines, &self.settings, also, &mut self.budget)?;
        if self.note.is_none() && std::mem::take(&mut self.starts_page) {
            paragraph.props.page_break_before = Some(true);
        }
        self.blocks.push(Block::Paragraph(paragraph));
        Ok(())
    }

    /// A new page starts here, and a section of this kind if one has to begin.
    fn new_page(&mut self, rest: &[u8], start: SectionStart) -> Result<(), Error> {
        // Only if there is no room for so many lines.
        let line = self.maker.grid.line.smallest().max(1);
        let count = match measure(rest) {
            Some((Measure::Own(amount), _)) => amount / 1000,
            Some((Measure::Length(length), _)) => length.smallest() / line,
            None => 0,
        };
        if count > 0 {
            if start != SectionStart::Page {
                self.lose(What::Section, How::Approximated);
            }
            self.together = usize::try_from(count).unwrap_or(0).min(100);
            return Ok(());
        }
        self.together = 0;
        if self.section.is_none() {
            // A page without text is there all the same.
            self.begin()?;
            self.blocks.push(Block::Paragraph(Paragraph::default()));
        } else if self.starts_page {
            self.lines.push(TextLine::default());
            self.finish(Also::default())?;
        }
        self.starts_page = true;
        self.start = start;
        Ok(())
    }

    fn command(&mut self, command: Command<'_>, line: Line<'_>) -> Result<(), Error> {
        let (name, rest) = match command {
            Command::Ruler(ruler) => {
                self.budget.memory(2 * line.bytes.len() + size_of::<Ruler>())?;
                self.settings.ruler = Arc::new(Ruler::of(ruler));
                return Ok(());
            }
            Command::Comment => {
                self.lose(What::Comment, How::Dropped);
                return Ok(());
            }
            Command::Unknown => {
                self.lose(What::Unknown, How::Dropped);
                return Ok(());
            }
            Command::Named(name, rest) => (name, rest),
        };
        let size = measure(rest).map(|found| found.0);
        let to = |place: &mut Measure| *place = size.unwrap_or(*place);
        let sheet = &mut self.now.sheet;
        match &name {
            b"PL" => sheet.length = size.or(sheet.length),
            b"TM" => to(&mut sheet.top),
            b"BM" => to(&mut sheet.bottom),
            b"HM" => to(&mut sheet.header),
            b"FM" => to(&mut sheet.footer),
            b"SM" => sheet.side = size.or(sheet.side),
            // Pages with an odd number are at the right: theirs is taken for all.
            b"OM" | b"EM" => {
                if name[0] == b'O' {
                    sheet.side = size.or(sheet.side);
                }
                self.lose(What::Section, How::Approximated);
            }
            b"ZM" => sheet.clear(),
            b"LA" => sheet.is_wide = switch(rest).unwrap_or(sheet.is_wide),
            b"PA" => self.new_page(rest, SectionStart::Page)?,
            b"EP" => self.new_page(rest, SectionStart::EvenPage)?,
            b"OP" => self.new_page(rest, SectionStart::OddPage)?,
            b"PC" => self.columns(rest),
            b"EC" => {
                self.begin()?;
                self.budget.memory(size_of::<Paragraph>() + size_of::<Inline>())?;
                let end = Inline::new(InlineKind::Break(Break::Column));
                self.blocks.push(Block::Paragraph(Paragraph { inlines: vec![end], ..Paragraph::default() }));
            }
            b"PN" => {
                let found = number(rest).map(|number| (number, NumberKind::Decimal)).or_else(|| {
                    let (number, is_large) = roman(rest)?;
                    Some((number, if is_large { NumberKind::UpperRoman } else { NumberKind::LowerRoman }))
                });
                match found {
                    Some((number, kind)) => (self.now.number, self.now.kind) = (Some(number), kind),
                    None => self.lose(What::Field, How::Dropped),
                }
            }
            b"LS" => self.settings.spacing = spacing(rest).unwrap_or(self.settings.spacing),
            b"RJ" => self.settings.is_justified = switch(rest).unwrap_or(self.settings.is_justified),
            b"WO" => self.settings.has_widows = switch(rest).unwrap_or(self.settings.has_widows),
            b"TL" => self.leader(rest),
            b"CE" => {
                self.begin()?;
                let text = rest.trim_ascii_start();
                let read = self.line(text, false, None)?;
                self.lines.push(read);
                self.finish(Also { is_centred: true, ..Also::default() })?;
            }
            b"HE" | b"EH" | b"OH" | b"FO" | b"EF" | b"OF" | b"HS" | b"FS" => self.take_band(name, rest)?,
            b"US" => self.style = self.style_of(rest),
            b"OC" => match line_height(rest) {
                Some(line) => self.settings.line = line,
                None => self.lose(What::CharacterFormat, How::Dropped),
            },
            b"FN" | b"FE" => self.take_note(name, rest)?,
            b"EN" => self.is_endnote = switch(rest).unwrap_or(self.is_endnote),
            b"NS" | b"CC" | b"RC" => self.lose(What::CharacterFormat, How::Dropped),
            b"GL" => self.lose(What::ParagraphFormat, How::Dropped),
            b"IG" => self.lose(What::Picture, How::Dropped),
            b"IN" | b"IB" => self.lose(What::Object, How::Dropped),
            b"GC" | b"GI" => self.lose(What::Field, How::Dropped),
            b"AV" | b"CF" | b"DC" | b"DF" | b"DP" | b"DU" | b"RL" | b"RU" | b"RV" | b"SV" | b"EI" | b"EL"
            | b"ID" | b"IE" | b"IF" | b"IU" | b"RP" | b"SK" | b"UN" | b"WC" | b"WF" | b"WL" | b"WM" => {
                self.lose(What::Field, How::Dropped);
            }
            // How the program works on the text, and how it prints. The head has the same settings in every file.
            _ if self.is_setting => {}
            _ => self.lose(What::Own, How::Dropped),
        }
        Ok(())
    }

    /// The number of the style that a command names, or of none.
    fn style_of(&mut self, text: &[u8]) -> u8 {
        let text = text.trim_ascii();
        match text.strip_prefix(b"=").unwrap_or(text).first().map(u8::to_ascii_uppercase) {
            Some(letter @ b'A'..=b'Z') => {
                let style = letter - b'A' + 1;
                if self.maker.style(Look { codes: 0, style }).is_none() {
                    self.lose(What::Style, How::Dropped);
                }
                style
            }
            _ => 0,
        }
    }

    fn columns(&mut self, rest: &[u8]) {
        let Some((Measure::Own(count), rest)) = measure(rest) else {
            self.lose(What::Section, How::Dropped);
            return;
        };
        let column = self.maker.grid.column;
        let rest = rest.trim_ascii_start();
        let gap = match measure(rest.strip_prefix(b",").unwrap_or(rest)) {
            Some((Measure::Own(amount), _)) => column.scaled(amount.min(50_000), 1000),
            Some((Measure::Length(length), _)) => length.min(Length::points(360)),
            None => column.scaled(5, 1),
        };
        let count = u16::try_from(count / 1000).unwrap_or(1).clamp(1, 20);
        let columns = Columns { count, gap, ..Columns::default() };
        if columns != self.now.columns {
            self.now.columns = columns;
            if self.section.is_some() && !self.starts_page {
                self.start = SectionStart::Continuous;
            }
        }
    }

    fn leader(&mut self, rest: &[u8]) {
        self.settings.leader = match rest.trim_ascii().first() {
            None => TabLeader::None,
            Some(b'.') => TabLeader::Dots,
            Some(b'-') => TabLeader::Hyphens,
            Some(b'_') => TabLeader::Line,
            Some(b'=') => TabLeader::Equals,
            Some(_) => {
                self.lose(What::ParagraphFormat, How::Approximated);
                TabLeader::Dots
            }
        };
    }

    /// A header or a footer, or whether there are any.
    fn take_band(&mut self, name: [u8; 2], rest: &[u8]) -> Result<(), Error> {
        let which = usize::from(name.contains(&b'F'));
        self.budget.memory(self.bands.len() + size_of::<AllBands>() + rest.len())?;
        self.budget.work(self.bands.len())?;
        if matches!(&name, b"HS" | b"FS") {
            let style = self.style_of(rest);
            Arc::make_mut(&mut self.bands).styles[which] = style;
            return Ok(());
        }
        if let (Some(is_on), b"HE" | b"FO") = (switch(rest), &name) {
            Arc::make_mut(&mut self.bands).are_on[which] = is_on;
            return Ok(());
        }
        // A digit is the number of a line. One space parts the text from the command.
        let (number, text) = match rest {
            [digit @ b'1'..=b'9', text @ ..] => (digit - b'0', text),
            _ => (1, rest),
        };
        let text = text.strip_prefix(b" ").unwrap_or(text);
        let line = (self.place + 1, text.to_vec());
        let bands = Arc::make_mut(&mut self.bands);
        bands.are_on[which] = true;
        let (odd, even) = &mut bands.lines[which];
        match &name {
            b"EH" | b"EF" => _ = even.get_or_insert_with(|| odd.clone()).insert(number, line),
            b"OH" | b"OF" => {
                even.get_or_insert_with(|| odd.clone());
                odd.insert(number, line);
            }
            _ => {
                if let Some(even) = even {
                    even.insert(number, line.clone());
                }
                odd.insert(number, line);
            }
        }
        Ok(())
    }

    /// A note stands in lines of its own, behind the text that it belongs to.
    fn take_note(&mut self, name: [u8; 2], rest: &[u8]) -> Result<(), Error> {
        if self.note.is_some() {
            self.end_note()?;
        }
        if name == *b"FE" {
            return Ok(());
        }
        self.begin()?;
        let blocks = std::mem::take(&mut self.blocks);
        self.note = Some(OpenNote { blocks, look: std::mem::take(&mut self.look) });
        let text = rest.trim_ascii();
        if !text.is_empty() {
            let read = self.line(text, false, None)?;
            self.lines.push(read);
            self.finish(Also::default())?;
            self.end_note()?;
        }
        Ok(())
    }

    /// Puts the note that was read at the end of the paragraph before it: the code for its place has not been seen in any file.
    fn end_note(&mut self) -> Result<(), Error> {
        self.finish(Also::default())?;
        let Some(OpenNote { blocks, look }) = self.note.take() else { return Ok(()) };
        self.look = look;
        self.budget.memory(size_of::<Note>() + size_of::<Inline>() + size_of::<Paragraph>())?;
        let kind = if self.is_endnote { NoteKind::Endnote } else { NoteKind::Footnote };
        let blocks = std::mem::replace(&mut self.blocks, blocks);
        let id = NoteId(self.document.notes.len() as u32);
        self.document.notes.push(Note { kind, mark: None, blocks });
        let sign = Inline::new(InlineKind::Note(id));
        let is_text =
            |block: &&mut Block| matches!(block, Block::Paragraph(paragraph) if !paragraph.is_empty());
        match self.blocks.iter_mut().rev().take(3).find(is_text) {
            Some(Block::Paragraph(paragraph)) => paragraph.inlines.push(sign),
            _ => {
                let paragraph = Paragraph { inlines: vec![sign], ..Paragraph::default() };
                self.blocks.push(Block::Paragraph(paragraph));
            }
        }
        self.lose(What::Note, How::Approximated);
        Ok(())
    }
}

/// How far a line may go on to the right of the text.
fn free(page: &Page) -> Length {
    (page.margins.right - Length::points(18)).max(Length::ZERO)
}
