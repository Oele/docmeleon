//! From a file to a document.

use std::sync::Arc;

use docmeleon_core::{Budget, Error, How, Length, Limits, Losses, Place, What};
use docmeleon_packing::charset::atari_st;
use docmeleon_text::{
    Alignment, Bands, Block, Break, CharProps, Document, Field, FieldKind, Inline, InlineKind, Label,
    ParaProps, Paragraph, Position, Section, SectionStart, Underline,
};

use crate::bands::{Band, Line};
use crate::file::{Code, File, HEAD, Setting, codes};
use crate::headings::Headings;
use crate::settings::{Edges, Settings, Sheet, Usual, half_lines, line_spacing};
use crate::survey::Survey;

/// The number of the page, in a header or a footer.
const PAGE: u8 = b'@';

/// Reads the document in a file, and says what of it the document does not have.
pub fn read(file: &File<'_>, limits: &Limits) -> Result<(Document, Losses), Error> {
    let mut budget = Budget::new(limits);
    let mut losses = Losses::new();
    let (text, is_cut) = whole(file.text());
    if is_cut || !file.is_whole() {
        losses.add(What::Damage, How::Dropped, Place::Byte((HEAD + text.len()) as u64));
    }
    let Survey { start, usual } = Survey::of(text, &mut budget)?;
    let document = Document {
        default_chars: CharProps {
            font: Some("Courier".into()),
            size: Some(usual.pitch.size()),
            ..CharProps::default()
        },
        // The program fills its pages, also if one line of a paragraph is alone on the next.
        default_paras: ParaProps {
            line_spacing: Some(line_spacing(usual.spacing)),
            widow_control: Some(false),
            ..ParaProps::default()
        },
        default_tab: Some(usual.pitch.letters(tab_width(file))),
        ..Document::default()
    };
    let mut reader = Reader {
        document,
        losses,
        budget,
        usual,
        settings: start,
        look: Look::default(),
        line: Building::default(),
        is_top: true,
        band: None,
        bands: Default::default(),
        is_open: [false; 2],
        headings: Headings::default(),
        blanks: 0,
        number: None,
        is_numbered: false,
        swaps: None,
        is_new_page: false,
        kept_lines: 0,
        told: None,
        section: None,
        part: Part::default(),
        parts: 0,
        count: 0,
    };
    for (at, code) in codes(text) {
        reader.code(HEAD + at, code)?;
    }
    reader.end()?;
    Ok((reader.document, reader.losses))
}

/// The text without what is behind its end, and whether some of it is not there: files that were copied from a disk with errors may
/// have zeros from the start of a sector on.
fn whole(text: &[u8]) -> (&[u8], bool) {
    const SECTOR: usize = 512;
    /// Fewer than that are lines without text.
    const LINES: usize = 32;
    let end = text.iter().rposition(|&byte| byte != 0).map_or(0, |last| last + 1);
    let sector = (HEAD + end).next_multiple_of(SECTOR) - HEAD;
    if text.len() >= sector + LINES {
        return (&text[..sector], true);
    }
    // The mark that other systems put at the end of a text, and with which they fill it up.
    let filled = text[..end].iter().rposition(|&byte| byte != 0x1a).map_or(0, |last| last + 1);
    (if filled < end { &text[..filled] } else { text }, false)
}

/// The letters between two tab stops, if they are as far apart as the first ones.
fn tab_width(file: &File<'_>) -> i32 {
    let mut stops = file.tabs();
    let (first, second) = (stops.next(), stops.next());
    first.zip(second).map_or(5, |(first, second)| (second - first) as i32)
}

/// What is turned on and off in the text.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Look {
    is_underlined: bool,
    is_wide: bool,
    /// Half lines above the line.
    raised: i8,
}

/// A line up to Return, which the program breaks where it has to: a paragraph.
#[derive(Default)]
struct Building {
    inlines: Vec<Inline>,
    label: Option<Label>,
    /// What it began with, if anything is in it.
    settings: Option<Settings>,
    /// Whether there is anything but blanks in it.
    has_text: bool,
    alignment: Alignment,
    /// Whether it is said to be the start of a paragraph.
    begins: bool,
    /// Whether it only ended a page if nothing else is in it: it is no line on the next one then.
    is_silent: bool,
    /// How many letters there are in its last printed line, and in the last word of that; and how many lines are full.
    column: i32,
    word: i32,
    lines: i32,
}

/// The text from a new page that it says itself to the next one. It becomes a section, or a part of one.
#[derive(Default)]
struct Part {
    start: SectionStart,
    sheet: Option<Sheet>,
    first_number: Option<u32>,
    swaps: Option<bool>,
    /// That of the first page, and that of the others.
    headers: [Arc<Band>; 2],
    footer: Arc<Band>,
    blocks: Vec<Block>,
    /// How high the text is so far in half lines, and whether it is past its first page.
    height: i32,
    is_past_first: bool,
}

impl Part {
    fn is_blank(&self) -> bool {
        self.blocks.iter().all(|block| matches!(block, Block::Paragraph(paragraph) if paragraph.is_empty()))
    }
}

struct Reader {
    document: Document,
    losses: Losses,
    budget: Budget,
    usual: Usual,
    settings: Settings,
    look: Look,
    line: Building,
    /// Whether this is the first line, on which the program puts how the text is to be printed.
    is_top: bool,
    /// The header (0) or footer (1) that this line is of, and what the text had before it.
    band: Option<(usize, Settings, Look)>,
    /// What the pages from here on have.
    bands: [Arc<Band>; 2],
    /// Whether another line may be added to them.
    is_open: [bool; 2],
    headings: Headings,
    /// How many blanks there were to fill in.
    blanks: usize,
    /// The number of this page, if the text says it.
    number: Option<u32>,
    /// Whether there has been a page number.
    is_numbered: bool,
    /// Whether headers have left and right the other way round on every other page, and those are the odd ones.
    swaps: Option<bool>,
    is_new_page: bool,
    /// How many lines are to be on one page from here on.
    kept_lines: i32,
    /// The page that could not be had.
    told: Option<Sheet>,
    /// The text of the last section but for the part that is being read.
    section: Option<Part>,
    part: Part,
    /// How many parts were ended, and how many paragraphs there were.
    parts: usize,
    count: u64,
}

impl Reader {
    fn code(&mut self, at: usize, code: Code<'_>) -> Result<(), Error> {
        let here = Place::Byte(at as u64);
        match code {
            Code::Letters(letters) => self.letters(letters)?,
            Code::Return => self.end_line()?,
            Code::Set(setting, number) => {
                self.settings.set(setting, number);
                if number.is_none() && setting != Setting::Style {
                    self.losses.add(What::ParagraphFormat, How::Dropped, here);
                }
            }
            // The first line is not printed if there are no letters in it.
            Code::Underline | Code::Wide | Code::Heading(_) if self.is_top && !self.line.has_text => {}
            Code::Center if !self.line.has_text => {
                self.drop_blanks();
                self.line.alignment = match self.line.alignment {
                    Alignment::Left => Alignment::Center,
                    _ => Alignment::Right,
                };
            }
            Code::Center => self.losses.add(What::ParagraphFormat, How::Dropped, here),
            Code::Paragraph => {
                if self.line.has_text {
                    self.end_paragraph()?;
                }
                self.line.begins = true;
            }
            Code::NewPage(number) => {
                if self.line.has_text {
                    self.end_paragraph()?;
                }
                match number.unwrap_or(0) {
                    0 => {
                        self.new_page()?;
                        self.line.is_silent = true;
                    }
                    lines => self.kept_lines = self.kept_lines.max(lines),
                }
            }
            Code::Header | Code::Footer => {
                let which = usize::from(code == Code::Footer);
                if !self.line.has_text && self.band.is_some_and(|(open, ..)| open == which) {
                    // Two header or footer commands followed by Return discontinue it.
                    self.drop_blanks();
                    self.is_open[which] = false;
                } else if self.line.has_text || self.band.is_some() {
                    self.losses.add(What::Header, How::Dropped, here);
                } else {
                    self.drop_blanks();
                    self.band = Some((which, self.settings, self.look));
                    self.look = Look::default();
                }
            }
            Code::PageNumber(number) => {
                let number = number.unwrap_or(1);
                self.number = Some(number.unsigned_abs());
                self.is_numbered = true;
                // This page is as it was typed, and the next one is not.
                self.swaps = (number < 0).then_some(number % 2 == 0);
            }
            Code::Heading(Some(0)) => self.headings.restart(),
            Code::Heading(Some(level)) => self.heading((level - 1).clamp(0, 8) as u8)?,
            Code::Heading(None) => self.losses.add(What::List, How::Dropped, here),
            Code::Comment(comment) => {
                if !comment.is_empty() {
                    self.losses.add(What::Comment, How::Dropped, here);
                }
                self.end_silent_line()?;
            }
            Code::Chain(_) => {
                self.losses.add(What::Object, How::Dropped, here);
                self.end_silent_line()?;
            }
            Code::Printer(_) | Code::Direct(_) => {
                self.losses.add(What::CharacterFormat, How::Dropped, here);
            }
            // Pauses of the printer, and a mark that was left behind.
            Code::Wait | Code::BlockMark => {}
            Code::Up => self.look.raised = (self.look.raised + 1).min(1),
            Code::Down => self.look.raised = (self.look.raised - 1).max(-1),
            Code::Underline => self.look.is_underlined = !self.look.is_underlined,
            Code::Wide => {
                self.look.is_wide = !self.look.is_wide;
                if self.look.is_wide {
                    self.losses.add(What::CharacterFormat, How::Approximated, here);
                }
            }
            Code::Blank => {
                self.blanks += 1;
                // The program shows it so, and asks for each in turn.
                let shown = Inline { props: self.chars(), ..Inline::text("?") };
                self.budget.memory(size_of::<Inline>() + 32)?;
                let kind = FieldKind::Word(format!("MERGEFIELD \"Entry{}\"", self.blanks));
                self.count_letters(b"?");
                self.inline(InlineKind::Field(Field { kind, result: vec![shown] }))?;
            }
            Code::End => self.losses.add(What::Character, How::Dropped, here),
        }
        Ok(())
    }

    fn letters(&mut self, letters: &[u8]) -> Result<(), Error> {
        self.count_letters(letters);
        if self.band.is_none() {
            return self.text(letters);
        }
        for (at, piece) in letters.split(|&byte| byte == PAGE).enumerate() {
            if at > 0 {
                self.inline(InlineKind::Field(Field { kind: FieldKind::PageNumber, result: Vec::new() }))?;
            }
            self.text(piece)?;
        }
        Ok(())
    }

    fn text(&mut self, letters: &[u8]) -> Result<(), Error> {
        if letters.is_empty() {
            return Ok(());
        }
        let letter = |&byte: &u8| if byte == 0x7f { '⌂' } else { atari_st(byte) };
        let text: String = letters.iter().map(letter).collect();
        self.budget.memory(text.len())?;
        let chars = self.chars();
        if let Some(Inline { props, kind: InlineKind::Text(last), .. }) = self.line.inlines.last_mut()
            && *props == chars
        {
            last.push_str(&text);
            return Ok(());
        }
        self.inline(InlineKind::Text(text))
    }

    fn inline(&mut self, kind: InlineKind) -> Result<(), Error> {
        self.budget.memory(size_of::<Inline>())?;
        self.line.settings.get_or_insert(self.settings);
        self.line.inlines.push(Inline { props: self.chars(), ..Inline::new(kind) });
        Ok(())
    }

    /// Breaks the lines as the program does, so that it is known how much of a page they fill.
    fn count_letters(&mut self, letters: &[u8]) {
        let settings = *self.line.settings.get_or_insert(self.settings);
        let each = if self.look.is_wide { 2 } else { 1 };
        let hanging = (-settings.indent).max(0);
        let line = &mut self.line;
        for &letter in letters {
            line.column = line.column.saturating_add(each);
            line.word = if letter == b' ' { 0 } else { line.word.saturating_add(each) };
            line.has_text |= letter != b' ';
            let width = (settings.width() - if line.begins && line.lines > 0 { hanging } else { 0 }).max(1);
            if line.column > width && line.word > 0 {
                line.lines += 1;
                line.column = if line.word > width { each } else { line.word };
                line.word = line.column;
            }
        }
    }

    /// What a letter has here that is not so in most of the text.
    fn chars(&self) -> CharProps {
        let pitch = self.settings.pitch();
        CharProps {
            size: (pitch != self.usual.pitch).then(|| pitch.size()),
            bold: (self.settings.style & 1 != 0).then_some(true),
            italic: (self.settings.style & 4 != 0).then_some(true),
            underline: self.look.is_underlined.then_some(Underline::Single),
            position: match self.look.raised {
                1.. => Some(Position::Super),
                0 => None,
                _ => Some(Position::Sub),
            },
            spacing: self.look.is_wide.then(|| pitch.letters(1)),
            ..CharProps::default()
        }
    }

    /// The number before a heading. In the middle of a line it is only text.
    fn heading(&mut self, level: u8) -> Result<(), Error> {
        let (item, label) = self.headings.next(level, &mut self.budget)?;
        self.count_letters(label.as_bytes());
        self.line.settings.get_or_insert(self.settings);
        if self.line.inlines.is_empty() && self.line.label.is_none() && self.band.is_none() {
            self.budget.memory(size_of::<Inline>())?;
            let inlines = vec![Inline { props: self.chars(), ..Inline::text(label) }];
            self.line.label = Some(Label { inlines, item: Some(item) });
            return Ok(());
        }
        self.losses.add(What::List, How::Replaced, Place::Paragraph(self.count));
        self.inline(InlineKind::Text(label))
    }

    /// Blanks before a command that is to stand at the start of a line.
    fn drop_blanks(&mut self) {
        let line = &mut self.line;
        line.inlines.clear();
        (line.settings, line.column, line.word, line.lines) = (None, 0, 0, 0);
    }

    fn end_line(&mut self) -> Result<(), Error> {
        let is_top = std::mem::take(&mut self.is_top);
        if let Some((which, settings, look)) = self.band.take() {
            self.end_band_line(which, settings, look)
        } else if (is_top || self.line.is_silent) && self.line.is_untouched() {
            self.line = Building::default();
            Ok(())
        } else {
            self.end_paragraph()
        }
    }

    /// The end of a line that prints nothing if there was no text before what ends it.
    fn end_silent_line(&mut self) -> Result<(), Error> {
        if self.band.is_some() || self.line.has_text {
            return self.end_line();
        }
        self.is_top = false;
        self.line = Building::default();
        Ok(())
    }

    fn end_band_line(&mut self, which: usize, before: Settings, look: Look) -> Result<(), Error> {
        let line = std::mem::take(&mut self.line);
        let mark = self.chars();
        let edges = self.edges(&line.settings.unwrap_or(self.settings), true);
        (self.settings, self.look) = (before, look);
        let is_page = |inline: &Inline| {
            matches!(inline.kind, InlineKind::Field(Field { kind: FieldKind::PageNumber, .. }))
        };
        if line.inlines.iter().any(is_page)
            && !std::mem::replace(&mut self.is_numbered, true)
            && (self.parts > 0 || self.part.is_past_first || self.is_new_page && !self.part.blocks.is_empty())
        {
            // The page where a number is first asked for is the first one, whatever is before it.
            self.number.get_or_insert(1);
        }
        let props = ParaProps {
            alignment: (line.alignment != Alignment::Left).then_some(line.alignment),
            line_spacing: (self.usual.spacing != 2).then(|| line_spacing(2)),
            ..ParaProps::default()
        };
        self.budget.memory(size_of::<Line>() + size_of::<Band>())?;
        let paragraph = Paragraph { props, inlines: line.inlines, mark, ..Paragraph::default() };
        let line = Line { paragraph, edges };
        let band = &mut self.bands[which];
        if self.is_open[which] && band.lines.len() < Band::LINES {
            Arc::make_mut(band).lines.push(line);
        } else {
            if self.is_open[which] {
                self.losses.add(What::Header, How::Dropped, Place::Paragraph(self.count));
            }
            let id = self.bands.iter().map(|band| band.id).max().unwrap_or(0) + 1;
            self.bands[which] = Arc::new(Band { id, lines: vec![line] });
        }
        self.is_open[which] = true;
        Ok(())
    }

    /// Where lines begin and end, but not beyond where the text needs them to.
    fn edges(&self, settings: &Settings, of_both: bool) -> Edges {
        let Edges { left, right } = settings.edges(of_both);
        Edges { left, right: right.min(self.usual.widest).max(left) }
    }

    fn end_paragraph(&mut self) -> Result<(), Error> {
        // The next line is as high as others again.
        let mark = self.chars();
        self.look.raised = 0;
        let Building { inlines, label, settings, alignment, begins, lines, .. } =
            std::mem::take(&mut self.line);
        self.budget.memory(size_of::<Block>())?;
        let settings = settings.unwrap_or(self.settings);
        let above = if begins { settings.above() } else { 0 };
        let mut props = ParaProps {
            line_spacing: (settings.spacing != self.usual.spacing).then(|| line_spacing(settings.spacing)),
            above: (above > 0).then(|| half_lines(above)),
            ..ParaProps::default()
        };
        if !inlines.is_empty() || label.is_some() {
            let around = match settings.sheet().columns {
                Some(columns) => columns.first(),
                None => self.usual.edges,
            };
            let mut edges = self.edges(&settings, false);
            let alignment = match alignment {
                Alignment::Left if settings.is_justified => Alignment::Justify,
                other => other,
            };
            let mut first = Length::ZERO;
            if begins && matches!(alignment, Alignment::Left | Alignment::Justify) {
                first = settings.pitch().letters(settings.indent);
                if settings.indent < 0 {
                    edges.left = edges.left - first;
                }
            }
            let [left, right] = edges.inside(around);
            props = ParaProps {
                alignment: (alignment != Alignment::Left).then_some(alignment),
                left,
                right,
                first_line: (first != Length::ZERO).then_some(first),
                ..props
            };
        }
        // The number of a heading is as the mark, and commands behind the text are for what follows.
        let mut mark = mark;
        if let Some(Label { inlines, item: Some(item) }) = &label {
            mark = inlines.first().map_or(mark, |inline| inline.props.clone());
            props.outline_level = Some(item.level);
        }
        let paragraph = Paragraph { props, label, inlines, mark, ..Paragraph::default() };
        self.place(paragraph, &settings, lines + 1, above)
    }

    /// A new page, or a new column if there are two.
    fn new_page(&mut self) -> Result<(), Error> {
        self.finish_footer();
        self.kept_lines = 0;
        if self.is_new_page {
            // The page between these two.
            let settings = self.settings;
            self.place(Paragraph::default(), &settings, 1, 0)?;
        }
        self.is_open = [false; 2];
        self.is_new_page = true;
        Ok(())
    }

    /// A footer can follow the last paragraph on the page it belongs to.
    fn finish_footer(&mut self) {
        if !self.is_open[1] || self.is_new_page || self.part.blocks.is_empty() {
            return;
        }
        if self.part.is_past_first {
            // The text has already flowed onto another page. Its footer cannot change here
            // without also replacing the footer of earlier pages in the same section.
            self.losses.add(What::Header, How::Dropped, Place::Paragraph(self.count));
        } else {
            self.part.footer = self.bands[1].clone();
            if let Some(number) = self.number.take() {
                self.part.first_number = Some(number);
            }
            self.part.swaps = self.swaps;
        }
    }

    /// Puts a paragraph in the text, on a new page if it is to begin one.
    fn place(
        &mut self,
        mut paragraph: Paragraph,
        settings: &Settings,
        lines: i32,
        above: i32,
    ) -> Result<(), Error> {
        let sheet = settings.sheet();
        let is_new_page = std::mem::take(&mut self.is_new_page);
        self.is_open = [false; 2];
        if !is_new_page && !self.part.blocks.is_empty() {
            self.change_paper(sheet);
        }
        if let Some(old) = self.part.sheet.filter(|_| !self.part.blocks.is_empty()) {
            let has_columns = old.has_columns_of(&sheet);
            if is_new_page && has_columns && sheet.columns.is_some() {
                self.budget.memory(size_of::<Inline>())?;
                paragraph.inlines.insert(0, Inline::new(InlineKind::Break(Break::Column)));
            } else if is_new_page || !has_columns {
                // Columns may begin on the page, but the program ends them only with it.
                let goes_on = !is_new_page && old.columns.is_none();
                // How much of the page is full, and that twice if it has two columns from here on.
                let height = self.part.height % old.room(settings.spacing);
                self.end_part(if goes_on { SectionStart::Continuous } else { SectionStart::Page })?;
                if goes_on {
                    self.part.height = if sheet.columns.is_some() { 2 * height } else { height };
                }
            }
        }
        if self.part.blocks.is_empty() {
            self.part.sheet = Some(sheet);
            self.part.headers = [self.bands[0].clone(), self.bands[0].clone()];
            self.part.footer = self.bands[1].clone();
        } else if self.has_other_bands() {
            if self.part.is_past_first && sheet.columns.is_none() {
                // Pages that begin in what follows have other ones.
                let height = self.part.height % sheet.room(settings.spacing);
                self.end_part(SectionStart::Continuous)?;
                self.part.height = height;
                self.part.sheet = Some(sheet);
                self.part.headers[0] = self.bands[0].clone();
            }
            // A header is for the pages after this one, and a footer for this one too.
            self.part.headers[1] = self.bands[0].clone();
            self.part.footer = self.bands[1].clone();
        }
        if let Some(number) = self.number.take() {
            if self.part.is_past_first {
                self.losses.add(What::Section, How::Dropped, Place::Paragraph(self.count));
            } else {
                self.part.first_number = Some(number);
            }
        }
        if self.kept_lines > lines {
            paragraph.props.keep_with_next = Some(true);
            paragraph.props.keep_together = (lines > 1).then_some(true);
        }
        self.kept_lines = (self.kept_lines - lines).max(0);
        self.part.swaps = self.swaps;
        self.part.blocks.push(Block::Paragraph(paragraph));
        self.count += 1;
        self.part.height =
            self.part.height.saturating_add(above).saturating_add(lines.saturating_mul(settings.spacing));
        self.part.is_past_first |= self.part.height > sheet.room(settings.spacing);
        Ok(())
    }

    /// The text says something else of its pages within one.
    fn change_paper(&mut self, new: Sheet) {
        let Some(old) = self.part.sheet.filter(|old| !old.has_paper_of(&new)) else { return };
        if !self.part.is_past_first && (old.top == new.top || self.part.is_blank()) {
            // It is said before the end of the first page, and counts for that.
            self.part.sheet = Some(Sheet { columns: old.columns, ..new });
        } else if !self.told.is_some_and(|told| told.has_paper_of(&new)) {
            self.told = Some(new);
            self.losses.add(What::Section, How::Dropped, Place::Paragraph(self.count));
        }
    }

    /// Whether the pages from here on have a header or a footer that those of the part do not have.
    fn has_other_bands(&self) -> bool {
        let Part { headers, footer, .. } = &self.part;
        headers[1].id != self.bands[0].id || footer.id != self.bands[1].id
    }

    /// Adds the part to the section before it if its pages are the same, and else makes it a section. The next one starts so.
    fn end_part(&mut self, next: SectionStart) -> Result<(), Error> {
        self.parts += 1;
        let mut part = std::mem::replace(&mut self.part, Part { start: next, ..Part::default() });
        if let Some(section) = &mut self.section {
            let is_same = |a: Option<Sheet>, b: Option<Sheet>| {
                a.zip(b)
                    .is_some_and(|(a, b)| a.has_paper_of(&b) && a.columns.is_none() && b.columns.is_none())
            };
            let header = section.headers[1].id;
            if part.first_number.is_none()
                && part.start == SectionStart::Page
                && is_same(part.sheet, section.sheet)
                && part.headers.iter().all(|band| band.id == header)
                && part.footer.id == section.footer.id
            {
                if let Some(Block::Paragraph(first)) = part.blocks.first_mut() {
                    first.props.page_break_before = Some(true);
                }
                section.blocks.append(&mut part.blocks);
                return Ok(());
            }
        }
        self.end_section()?;
        self.section = Some(part);
        Ok(())
    }

    fn end_section(&mut self) -> Result<(), Error> {
        let Some(part) = self.section.take() else { return Ok(()) };
        let Part { start, sheet, first_number, swaps, headers: [first, other], footer, blocks, .. } = part;
        let sheet = sheet.unwrap_or_else(|| self.settings.sheet());
        if sheet.is_endless() {
            self.losses.add(What::Section, How::Approximated, Place::Document);
        }
        let (page, edges, columns) = sheet.page(&self.usual, footer.lines.len());
        let first_page_differs = first.id != other.id;
        // The bands of odd pages and those of even ones.
        let are_swapped = [swaps == Some(true), swaps == Some(false)];
        let mut bands = |first: &Band, other: &Band| -> Result<Bands, Error> {
            let mut blocks = |band: &Band, is_swapped| -> Result<_, Error> {
                let blocks = band.blocks(edges, is_swapped);
                self.budget.memory(blocks.as_deref().map_or(0, cost))?;
                Ok(blocks)
            };
            Ok(Bands {
                first: if first_page_differs { blocks(first, false)? } else { None },
                other: blocks(other, are_swapped[0])?,
                even: if swaps.is_some() { blocks(other, are_swapped[1])? } else { None },
            })
        };
        let headers = bands(&first, &other)?;
        let footers = bands(&footer, &footer)?;
        self.document.even_pages_differ |= swaps.is_some();
        self.budget.memory(size_of::<Section>())?;
        self.document.sections.push(Section {
            start,
            page,
            columns,
            first_page: first_number,
            first_page_differs,
            headers,
            footers,
            blocks,
            ..Section::default()
        });
        Ok(())
    }

    fn end(&mut self) -> Result<(), Error> {
        if self.band.is_some() || !self.line.inlines.is_empty() || self.line.label.is_some() {
            self.end_line()?;
        }
        if self.section.is_some() && self.part.is_blank() {
            // A last page without text: the program was told to put the paper out.
            self.part.blocks.clear();
        } else {
            if self.part.blocks.is_empty() {
                let settings = self.settings;
                self.place(Paragraph::default(), &settings, 1, 0)?;
            }
            self.finish_footer();
            let unused_header = self.part.headers[1].id != self.bands[0].id && !self.bands[0].is_blank();
            let unused_footer = self.is_new_page && self.is_open[1] && !self.bands[1].is_blank();
            if unused_header || unused_footer {
                // They were for pages that there are not.
                self.losses.add(What::Header, How::Dropped, Place::Document);
            }
            self.end_part(SectionStart::Page)?;
        }
        self.end_section()?;
        self.document.lists = std::mem::take(&mut self.headings.lists);
        if self.document.even_pages_differ {
            self.fill_even_pages()?;
        }
        Ok(())
    }

    /// Sections of which all pages have the same headers and footers have to say so if others do not.
    fn fill_even_pages(&mut self) -> Result<(), Error> {
        for section in &mut self.document.sections {
            for bands in [&mut section.headers, &mut section.footers] {
                if bands.even.is_none()
                    && let Some(other) = &bands.other
                {
                    self.budget.memory(cost(other))?;
                    bands.even = Some(other.clone());
                }
            }
        }
        Ok(())
    }
}

/// How much memory a copy of a header or footer takes.
fn cost(blocks: &[Block]) -> usize {
    let inlines = blocks.iter().flat_map(|block| match block {
        Block::Paragraph(paragraph) => &paragraph.inlines[..],
        Block::Table(_) => &[],
    });
    let each = inlines.map(|inline| {
        size_of::<Inline>() + if let InlineKind::Text(text) = &inline.kind { text.len() } else { 0 }
    });
    size_of_val(blocks) + each.sum::<usize>()
}

impl Building {
    /// Whether nothing is in the line that is printed.
    fn is_untouched(&self) -> bool {
        self.inlines.is_empty() && self.label.is_none() && self.alignment == Alignment::Left && !self.begins
    }
}
