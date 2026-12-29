//! From a file to a document.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use docmeleon_core::{Budget, Error, How, Length, Limits, Losses, Place, What};
use docmeleon_text::{
    Alignment, Bands, Block, Bookmark, CharProps, Document, Field, FieldKind, Inline, InlineKind,
    LineSpacing, ParaProps, Paragraph, Position, Section, Underline,
};

use crate::file::{File, Record};
use crate::letters::{is_inverse, letter};
use crate::options::{Lines, Options, Paper};

/// The options, by the second byte of their record.
mod option {
    pub(super) const HEADER_END: u8 = 0xd5;
    pub(super) const FOOTER_END: u8 = 0xd6;
    pub(super) const HEADER: u8 = 0xec;
    pub(super) const FOOTER: u8 = 0xed;
}

/// Reads the document in a file, and says what of it the document does not have.
pub fn read(file: &File<'_>, limits: &Limits) -> Result<(Document, Losses), Error> {
    let mut budget = Budget::new(limits);
    let survey = Survey::of(file, &mut budget)?;
    let options = Options {
        paper: Paper::default(),
        lines: Lines::default(),
        alignment: Alignment::Left,
        indent: 0,
        tabs: file.tabs().to_vec(),
        least_margin: file.least_margin(),
    };
    let font: Arc<str> = "Courier".into();
    let default_chars = CharProps { font: Some(font), ..survey.lines.pitch.chars().without(&plain_chars()) };
    // The program does not leave one line of a paragraph alone on a page.
    let default_paras = ParaProps {
        line_spacing: Some(LineSpacing::Exactly(survey.lines.height(1))),
        widow_control: Some(true),
        ..ParaProps::default()
    };
    let document = Document {
        default_chars,
        default_paras,
        default_tab: Some(survey.lines.pitch.letters(5)),
        ..Document::default()
    };
    let mut reader = Reader {
        document,
        losses: Losses::new(),
        budget,
        main: survey.lines,
        closed_bands: survey.closed_bands,
        is_french: file.is_french(),
        options,
        look: Look::default(),
        paragraph: Building::default(),
        band: None,
        header: Arc::default(),
        footer: Arc::default(),
        number: None,
        new_pages: 0,
        above: Length::ZERO,
        is_group: false,
        markers: HashMap::new(),
        section: None,
        part: Part::default(),
    };
    for (at, record) in file.records() {
        reader.record(at, record)?;
    }
    reader.end()?;
    Ok((reader.document, reader.losses))
}

fn plain_chars() -> CharProps {
    CharProps { spacing: Some(Length::ZERO), ..CharProps::default() }
}

fn plain_paras() -> ParaProps {
    ParaProps {
        alignment: Some(Alignment::Left),
        left: Some(Length::ZERO),
        right: Some(Length::ZERO),
        first_line: Some(Length::ZERO),
        ..ParaProps::default()
    }
}

/// What has to be known of the whole of a file before its first paragraph is made.
struct Survey {
    /// What most lines have.
    lines: Lines,
    /// The headers and footers that have an end, by their place. Version 3 brought these; before it they were one line.
    closed_bands: HashSet<usize>,
}

impl Survey {
    fn of(file: &File<'_>, budget: &mut Budget) -> Result<Survey, Error> {
        budget.work(file.data().len())?;
        let mut lines = Lines::default();
        let mut counts: HashMap<Lines, (usize, usize)> = HashMap::new();
        let mut closed_bands = HashSet::new();
        let mut band = None;
        for (at, record) in file.records() {
            match record {
                Record::Line { .. } => {
                    if !counts.contains_key(&lines) {
                        budget.memory(2 * size_of::<(Lines, (usize, usize))>())?;
                    }
                    let first = counts.len();
                    counts.entry(lines).or_insert((0, first)).0 += 1;
                }
                Record::Option(option::HEADER, _) => band = Some((at, option::HEADER_END)),
                Record::Option(option::FOOTER, _) => band = Some((at, option::FOOTER_END)),
                Record::Option(kind @ (option::HEADER_END | option::FOOTER_END), _) => {
                    if let Some((start, _)) = band.take().filter(|&(_, end)| end == kind) {
                        budget.memory(2 * size_of::<usize>())?;
                        closed_bands.insert(start);
                    }
                }
                Record::Option(kind, number) => {
                    lines.set(kind, number);
                }
                _ => {}
            }
        }
        // The first of those that have most lines.
        let most = counts.into_iter().max_by_key(|&(_, (count, first))| (count, std::cmp::Reverse(first)));
        Ok(Survey { lines: most.map_or(lines, |(lines, _)| lines), closed_bands })
    }
}

impl Lines {
    /// Whether it was one of these options.
    fn set(&mut self, kind: u8, number: u8) -> bool {
        match kind {
            0xd9 => self.left = number,
            0xda => self.right = number,
            0xdb => self.pitch = crate::letters::Pitch::of(number),
            0xe5 => self.per_inch = number,
            0xe6..=0xe8 => self.each = kind - 0xe5,
            _ => return false,
        }
        true
    }
}

impl Paper {
    fn set(&mut self, kind: u8, number: u8) -> bool {
        match kind {
            0xd8 => self.platen = number,
            0xe2 => self.height = number,
            0xe3 => self.top = number,
            0xe4 => self.bottom = number,
            _ => return false,
        }
        true
    }
}

/// How letters look beside how wide they are.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Look {
    is_bold: bool,
    is_underlined: bool,
    position: Position,
}

/// A paragraph of which not all lines have been read.
#[derive(Default)]
struct Building {
    inlines: Vec<Inline>,
    lines: usize,
    has_tabs: bool,
}

/// A header or a footer.
#[derive(Default)]
struct Band {
    /// Which one it is in the file, or 0 for none.
    id: usize,
    blocks: Vec<Block>,
    height: Length,
    /// How much memory a copy of it takes.
    cost: usize,
}

/// The one that is being read: whether it is a footer, whether it has an end of its own, and how much memory was left before it.
struct Open {
    is_footer: bool,
    is_closed: bool,
    memory: usize,
    band: Band,
}

/// The text from a new page that it says itself to the next one. It becomes a section, or a part of one.
#[derive(Default)]
struct Part {
    paper: Paper,
    first_number: Option<u32>,
    /// That of the first page, and that of the others.
    headers: [Arc<Band>; 2],
    footer: Arc<Band>,
    blocks: Vec<Block>,
    /// How high the text is so far, and whether it is past its first page.
    height: Length,
    is_past_first: bool,
}

struct Reader {
    document: Document,
    losses: Losses,
    budget: Budget,
    main: Lines,
    closed_bands: HashSet<usize>,
    is_french: bool,
    options: Options,
    look: Look,
    paragraph: Building,
    band: Option<Open>,
    /// What the pages from here on have above and below their text.
    header: Arc<Band>,
    footer: Arc<Band>,
    /// The number of this page, if the text says it.
    number: Option<u32>,
    /// How many new pages begin before the next paragraph.
    new_pages: usize,
    /// The room above the next paragraph.
    above: Length,
    is_group: bool,
    /// How often there was a marker with a number.
    markers: HashMap<u8, usize>,
    /// The text of the last section but for the part that is being read.
    section: Option<Part>,
    part: Part,
}

impl Reader {
    fn record(&mut self, at: usize, record: Record<'_>) -> Result<(), Error> {
        let here = Place::Byte(at as u64);
        match record {
            Record::Line { is_last, text } => {
                self.line(text, here)?;
                if is_last {
                    self.end_paragraph()?;
                }
            }
            Record::Return => {
                self.paragraph.lines += 1;
                self.end_paragraph()?;
            }
            Record::Ruler(tabs) => tabs.clone_into(&mut self.options.tabs),
            Record::Option(kind, number) => self.option(at, kind, number)?,
            Record::Damage => self.losses.add(What::Damage, How::Dropped, here),
        }
        Ok(())
    }

    fn option(&mut self, at: usize, kind: u8, number: u8) -> Result<(), Error> {
        let here = Place::Byte(at as u64);
        // Page breaks that the program worked out may be within a paragraph; nothing else is.
        if !matches!(kind, 0xf4..=0xf7) && self.paragraph.lines > 0 {
            self.end_paragraph()?;
        }
        if self.options.lines.set(kind, number) || self.options.paper.set(kind, number) {
            return Ok(());
        }
        match kind {
            // The program's own mark of a ruler, and pauses of the printer.
            0xd4 | 0xf0 | 0xf1 => {}
            option::HEADER_END | option::FOOTER_END => self.end_band(),
            0xd7 => self.options.alignment = Alignment::Right,
            0xdf => self.options.alignment = Alignment::Justify,
            0xe0 => self.options.alignment = Alignment::Left,
            0xe1 => self.options.alignment = Alignment::Center,
            // Two fonts of the printer's own in which letters are not equally wide.
            0xdc | 0xdd => self.losses.add(What::Font, How::Approximated, here),
            0xde => self.options.indent = number,
            0xe9 => self.new_pages += 1,
            0xea => self.is_group = true,
            0xeb => {
                self.is_group = false;
                if let Some(Block::Paragraph(last)) = self.part.blocks.last_mut() {
                    last.props.keep_with_next = None;
                }
            }
            option::HEADER | option::FOOTER => {
                self.end_band();
                let is_closed = self.closed_bands.contains(&at);
                let memory = self.budget.memory_left();
                let band = Band { id: at, ..Band::default() };
                self.band = Some(Open { is_footer: kind == option::FOOTER, is_closed, memory, band });
            }
            0xee => self.above = self.above + self.options.lines.height(number.into()),
            0xef => self.number = Some(number.into()),
            0xf3 => self.number = Some(256 + u32::from(number)),
            0xf2 => self.marker(number)?,
            0xf4..=0xf7 => self.part.is_past_first |= !self.part.blocks.is_empty(),
            _ => self.losses.add(What::Unknown, How::Dropped, here),
        }
        Ok(())
    }

    /// A marker is a number at the start of a line, which may be there more than once.
    fn marker(&mut self, number: u8) -> Result<(), Error> {
        let count = self.markers.entry(number).or_default();
        *count += 1;
        let name = if *count == 1 { format!("Marker_{number}") } else { format!("Marker_{number}_{count}") };
        let name: Arc<str> = name.into();
        self.budget.memory(name.len())?;
        self.inline(InlineKind::Bookmark(Bookmark::Start(name.clone())), CharProps::default())?;
        self.inline(InlineKind::Bookmark(Bookmark::End(name)), CharProps::default())
    }

    fn line(&mut self, text: &[u8], here: Place) -> Result<(), Error> {
        self.paragraph.lines += 1;
        let mut from = 0;
        for (at, &code) in text.iter().enumerate() {
            if !matches!(code, 0..=0x1f | 0x7f..) {
                continue;
            }
            self.text(&text[from..at])?;
            from = at + 1;
            let field = match code {
                1 | 2 => {
                    self.look.is_bold = code == 1;
                    None
                }
                3 => {
                    self.look.position = Position::Super;
                    None
                }
                5 => {
                    self.look.position = Position::Sub;
                    None
                }
                4 | 6 => {
                    self.look.position = Position::Normal;
                    None
                }
                7 | 8 => {
                    self.look.is_underlined = code == 7;
                    None
                }
                9 => Some(FieldKind::PageNumber),
                0x0e => Some(FieldKind::Date),
                0x0f => Some(FieldKind::Time),
                0x0b => {
                    self.letters("\u{a0}")?;
                    None
                }
                0x16 => {
                    self.paragraph.has_tabs = true;
                    self.inline(InlineKind::Tab, self.chars())?;
                    None
                }
                // What a tab fills on the screen.
                0x17 => None,
                // The name of a field stands behind the first of these, and stays. At the other one something is typed while the
                // text is printed.
                0x0c => {
                    self.losses.add(What::Field, How::Approximated, here);
                    None
                }
                0x0a => {
                    self.losses.add(What::Field, How::Dropped, here);
                    None
                }
                // Codes for the printer that the user made up.
                0x10..=0x15 => {
                    self.losses.add(What::CharacterFormat, How::Dropped, here);
                    None
                }
                0x80.. => {
                    if is_inverse(code) {
                        self.losses.add(What::CharacterFormat, How::Dropped, here);
                    }
                    self.letters(letter(code, self.is_french).encode_utf8(&mut [0; 4]))?;
                    None
                }
                _ => {
                    self.losses.add(What::Character, How::Dropped, here);
                    None
                }
            };
            if let Some(kind) = field {
                self.inline(InlineKind::Field(Field { kind, result: Vec::new() }), self.chars())?;
            }
        }
        self.text(&text[from..])?;
        // These end with the line.
        self.look.position = Position::Normal;
        Ok(())
    }

    /// Letters of ASCII.
    fn text(&mut self, text: &[u8]) -> Result<(), Error> {
        if self.is_french {
            let text: String = text.iter().map(|&code| letter(code, true)).collect();
            return self.letters(&text);
        }
        self.letters(std::str::from_utf8(text).unwrap_or_default())
    }

    fn letters(&mut self, text: &str) -> Result<(), Error> {
        if text.is_empty() {
            return Ok(());
        }
        self.budget.memory(text.len())?;
        let chars = self.chars();
        if let Some(Inline { props, kind: InlineKind::Text(last), .. }) = self.paragraph.inlines.last_mut()
            && *props == chars
        {
            last.push_str(text);
            return Ok(());
        }
        self.inline(InlineKind::Text(text.into()), chars)
    }

    fn inline(&mut self, kind: InlineKind, props: CharProps) -> Result<(), Error> {
        self.budget.memory(size_of::<Inline>())?;
        self.paragraph.inlines.push(Inline { props, ..Inline::new(kind) });
        Ok(())
    }

    /// What a letter has here that is not so in most of the text.
    fn chars(&self) -> CharProps {
        let Look { is_bold, is_underlined, position } = self.look;
        CharProps {
            bold: is_bold.then_some(true),
            underline: is_underlined.then_some(Underline::Single),
            position: (position != Position::Normal).then_some(position),
            ..self.options.lines.pitch.chars().beyond(&self.document.default_chars, &plain_chars())
        }
    }

    fn end_paragraph(&mut self) -> Result<(), Error> {
        self.look = Look::default();
        let Building { inlines, lines, has_tabs } = std::mem::take(&mut self.paragraph);
        let lines = lines.max(1);
        self.budget.memory(size_of::<Block>())?;
        let platen = self.platen();
        let mut props = self.options.paragraph(&self.main, platen);
        if has_tabs {
            let stops = self.options.stops(self.main.left);
            self.budget.memory(stops.len() * size_of::<docmeleon_text::TabStop>())?;
            props.tabs = Some(stops);
        }
        let mut props = props.without(&plain_paras()).without(&self.document.default_paras);
        let height = self.above + self.options.lines.height(lines);
        if self.above > Length::ZERO {
            props.above = Some(std::mem::replace(&mut self.above, Length::ZERO));
        }
        let paragraph = Paragraph { props, inlines, mark: self.chars(), ..Paragraph::default() };
        if let Some(open) = &mut self.band {
            open.band.blocks.push(Block::Paragraph(paragraph));
            open.band.height = open.band.height + height;
            if !open.is_closed {
                self.end_band();
            }
            return Ok(());
        }
        self.place(paragraph, height)
    }

    /// The platen of the pages that the next paragraph is on.
    fn platen(&self) -> u8 {
        let is_first = self.part.blocks.is_empty() || self.new_pages > 0;
        if is_first { self.options.paper.platen } else { self.part.paper.platen }
    }

    /// The header or footer that was read is that of the pages from here on. One without text ends the one before it.
    fn end_band(&mut self) {
        /// The lines without text between the text and a header or footer of one line. Those with an end have their own.
        const BETWEEN: usize = 2;
        let Some(Open { is_footer, is_closed, memory, mut band }) = self.band.take() else { return };
        if !is_closed {
            band.height = band.height + self.options.lines.height(BETWEEN);
        }
        band.cost = memory - self.budget.memory_left();
        let is_blank =
            |block: &Block| matches!(block, Block::Paragraph(paragraph) if paragraph.inlines.is_empty());
        if band.blocks.iter().all(is_blank) {
            band = Band::default();
        }
        *(if is_footer { &mut self.footer } else { &mut self.header }) = Arc::new(band);
    }

    /// Puts a paragraph in the text, on a new page if it is to begin one.
    fn place(&mut self, mut paragraph: Paragraph, height: Length) -> Result<(), Error> {
        let new_pages = std::mem::take(&mut self.new_pages);
        if new_pages > 0 && !self.part.blocks.is_empty() {
            for _ in 1..new_pages {
                self.budget.memory(size_of::<Block>())?;
                let props = ParaProps { page_break_before: Some(true), ..ParaProps::default() };
                self.part.blocks.push(Block::Paragraph(Paragraph { props, ..Paragraph::default() }));
            }
            self.end_part()?;
        }
        if self.part.blocks.is_empty() {
            self.part.paper = self.options.paper;
            self.part.headers = [self.header.clone(), self.header.clone()];
            self.part.footer = self.footer.clone();
        } else if !self.part.is_past_first && self.has_other_pages() {
            // Options for the pages after the first text of one. A header is for the pages after this one then, and a footer for this
            // one too.
            self.part.headers[1] = self.header.clone();
            self.part.footer = self.footer.clone();
            self.part.paper = self.options.paper;
        }
        if let Some(number) = self.number.take() {
            if self.part.is_past_first {
                self.losses.add(What::Section, How::Dropped, Place::Paragraph(self.count()));
            } else {
                self.part.first_number = Some(number);
            }
        }
        if self.is_group {
            paragraph.props.keep_together = Some(true);
            paragraph.props.keep_with_next = Some(true);
        }
        self.part.blocks.push(Block::Paragraph(paragraph));
        self.part.height = self.part.height + height;
        let page = self.part.paper.page(&self.main, Length::ZERO, Length::ZERO);
        let room = page.height - page.margins.top - page.margins.bottom;
        self.part.is_past_first |= self.part.height > room;
        Ok(())
    }

    /// How many paragraphs there were.
    fn count(&self) -> u64 {
        let done: usize = self.document.sections.iter().map(|section| section.blocks.len()).sum();
        let last = self.section.as_ref().map_or(0, |part| part.blocks.len());
        (done + last + self.part.blocks.len()) as u64
    }

    /// Whether the options for the pages are other ones than those of the part.
    fn has_other_pages(&self) -> bool {
        let Part { paper, headers, footer, .. } = &self.part;
        *paper != self.options.paper || headers[1].id != self.header.id || footer.id != self.footer.id
    }

    /// Adds the part to the section before it if its pages are the same, and else makes it a section.
    fn end_part(&mut self) -> Result<(), Error> {
        let mut part = std::mem::take(&mut self.part);
        if let Some(section) = &mut self.section {
            let header = section.headers[1].id;
            if part.first_number.is_none()
                && part.paper == section.paper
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
        let Some(Part { paper, first_number, headers: [first, other], footer, blocks, .. }) =
            self.section.take()
        else {
            return Ok(());
        };
        let page = paper.page(&self.main, other.height.max(first.height), footer.height);
        let first_page_differs = first.id != other.id;
        let mut copy = |band: &Band, is_there: bool| -> Result<Option<Vec<Block>>, Error> {
            if !is_there || band.blocks.is_empty() {
                return Ok(None);
            }
            self.budget.memory(band.cost)?;
            Ok(Some(band.blocks.clone()))
        };
        self.document.sections.push(Section {
            page,
            first_page: first_number,
            first_page_differs,
            headers: Bands {
                first: copy(&first, first_page_differs)?,
                other: copy(&other, true)?,
                ..Bands::default()
            },
            footers: Bands {
                first: copy(&footer, first_page_differs)?,
                other: copy(&footer, true)?,
                ..Bands::default()
            },
            blocks,
            ..Section::default()
        });
        Ok(())
    }

    fn end(&mut self) -> Result<(), Error> {
        self.end_band();
        if self.paragraph.lines > 0 || !self.paragraph.inlines.is_empty() {
            self.end_paragraph()?;
        }
        if self.part.blocks.is_empty() {
            self.place(Paragraph::default(), Length::ZERO)?;
        }
        // What was said for pages that no text began.
        if self.has_other_pages() {
            self.losses.add(What::Section, How::Dropped, Place::Document);
        }
        self.end_part()?;
        self.end_section()
    }
}
