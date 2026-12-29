//! From a file to a document.

use std::collections::BTreeMap;

use docmeleon_core::{Budget, Error, How, Length, Limits, Losses, Place, Unit, What};
use docmeleon_text::{
    Alignment, Bands, Block, Break, CharProps, Column, Columns, Document, Field, FieldKind, Font, Inline,
    InlineKind, LineSpacing, Note, NoteId, NumberKind, ParaProps, Paragraph, Position, Section, SectionStart,
    Strike, TabStop, Underline,
};

use crate::codes::{Code, Codes, parts, word};
use crate::file::{self, File};
use crate::fonts::FontId;
use crate::formats::{self, Format, Lines, Pages, Stop, Stops, length};
use crate::letters::{self, letter};
use crate::lines::{Look, Open, Piece, Printed};

/// The number of a unit of text, in figures.
type UnitName = [u8; 6];
/// From this number on units have the text of notes, if a file does not say it.
const NOTES_FROM: UnitName = [0xf9, 0xf0, 0xf0, 0xf0, 0xf0, 0xf0];

/// Languages by the numbers of their dictionaries.
const LANGUAGES: [&str; 12] = [
    "en-US", "en-GB", "de-DE", "nl-NL", "fr-FR", "fr-CA", "it-IT", "es-ES", "sv-SE", "fi-FI", "da-DK",
    "nb-NO",
];

/// Reads the document in a file, and says what of it the document does not have.
pub fn read(file: &File<'_>, limits: &Limits) -> Result<(Document, Losses), Error> {
    let mut reader = Reader::new(file, Budget::new(limits))?;
    reader.budget.work(file.len())?;
    reader.units(file)?;
    reader.end()
}

/// A stretch of text that is being read.
struct Flow {
    place: Where,
    /// Lines as the format of the page has them, and as they are now.
    usual: Lines,
    lines: Lines,
    /// The table of letters.
    page: u16,
    look: Look,
    blocks: Vec<Block>,
    open: Open,
    /// Where in the file the paragraph begins.
    begins: usize,
    /// A line ended here. What comes next tells whether the paragraph goes on.
    soft: bool,
    /// Where lines start, from the left margin on: tabs can move it for the rest of a paragraph.
    indent: i64,
    /// This line is not as the others.
    alignment: Option<Alignment>,
    /// Room above the next paragraph.
    above: i64,
    starts: Option<Break>,
    /// Paragraphs stay on one page.
    is_kept: bool,
    level: Option<u8>,
    /// Text that a program made of what is elsewhere in the file: it ends with a code of this number.
    skipped: Option<u8>,
    /// Such text is over, but not its last line.
    ends_skipped_line: bool,
    /// The place of the field whose text is being read.
    field: Option<usize>,
    /// The line went on below itself, without going back to the left.
    is_below: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Where {
    Body,
    Band,
    Note,
}

impl Flow {
    fn new(place: Where, lines: Lines, usual_page: u16) -> Flow {
        let mut flow = Flow {
            place,
            usual: lines.clone(),
            lines: Lines::default(),
            page: usual_page,
            look: Look::default(),
            blocks: Vec::new(),
            open: Open::default(),
            begins: 0,
            soft: false,
            indent: 0,
            alignment: None,
            above: 0,
            starts: None,
            is_kept: false,
            level: None,
            skipped: None,
            ends_skipped_line: false,
            field: None,
            is_below: false,
        };
        flow.set_lines(lines, usual_page);
        flow
    }

    /// What holds for lines from here on.
    fn set_lines(&mut self, lines: Lines, usual_page: u16) {
        self.look = Look { font: lines.font, color: lines.color, ..self.look };
        self.page = lines.page.unwrap_or(usual_page);
        self.lines = lines;
        self.indent = 0;
        if !self.open.is_begun {
            self.open = Open::new(0);
        }
    }
}

struct Reader<'a> {
    budget: Budget,
    losses: Losses,
    document: Document,
    /// What paragraphs say beyond: the lines of the first format.
    paras: ParaProps,
    fonts: Vec<FontId>,
    /// The table of letters that holds where nothing else is said.
    page: u16,
    notes: BTreeMap<UnitName, Vec<(usize, &'a [u8])>>,
    /// The number that the next note gets, and the one that it gets by itself.
    note_numbers: Option<[u32; 2]>,
    /// The formats for the whole of the document, and the one that text goes back to.
    formats: [Format<'a>; 2],
    chosen: usize,
    /// How the pages of this section are.
    now: Format<'a>,
    columns: Columns,
    /// A format begins with the text to come. It is known whether that is on a first page.
    next: Option<bool>,
    /// How this section starts, and whether that is on a first page.
    start: SectionStart,
    is_first: bool,
    /// Whether an earlier section has headers and footers: on all pages, first ones and even ones.
    had: [[bool; 3]; 2],
    /// Where in a numbered list this is.
    item: u32,
}

impl<'a> Reader<'a> {
    fn new(file: &File<'a>, mut budget: Budget) -> Result<Reader<'a>, Error> {
        budget.work(file.len())?;
        let mut losses = Losses::new();
        if file.is_damaged() {
            losses.add(What::Damage, How::Dropped, Place::Document);
        }
        let mut formats = [Format::default(), Format::default()];
        let mut document = Document::default();
        let mut page = letters::USUAL;
        let mut notes: BTreeMap<UnitName, Vec<(usize, &'a [u8])>> = BTreeMap::new();
        let mut notes_from = NOTES_FROM;
        let mut language = None;
        let mut unit = None;
        // The headers and footers after a format belong to it.
        let mut last = None;
        for field in file.fields() {
            match field.kind {
                file::DOCUMENT => {
                    page = word(field.bytes, 2).filter(|&page| page != 0).unwrap_or(page);
                    let name = |at: usize| field.bytes.get(at..)?.first_chunk::<6>().copied();
                    notes_from = name(21).filter(|name| name[0] >= 0xf0).unwrap_or(notes_from);
                    language = field.bytes.get(19..21).and_then(|id| {
                        let number = letters::name(letters::USUAL, id).parse::<usize>().ok()?;
                        LANGUAGES.get(number.checked_sub(1)?)
                    });
                }
                file::PRIMARY_FORMAT | file::ALTERNATE_FORMAT => {
                    let which = usize::from(field.kind == file::ALTERNATE_FORMAT);
                    formats[which] = Format::default();
                    formats[which].take(field);
                    last = Some(which);
                }
                file::UNIT_PREFIX => {
                    last = None;
                    unit = field.bytes.first_chunk::<6>().copied().filter(|name| *name >= notes_from);
                    if let Some(name) = unit {
                        budget.memory(size_of::<(UnitName, Vec<(usize, &[u8])>)>())?;
                        notes.entry(name).or_default();
                    }
                }
                file::BODY => {
                    if let Some(texts) = unit.and_then(|name| notes.get_mut(&name)) {
                        budget.memory(size_of::<(usize, &[u8])>())?;
                        texts.push((field.place, field.bytes));
                    }
                }
                [file::TEXT_CLASS, 2 | 3 | 5 | 6] if !field.bytes.is_empty() => {
                    document.even_pages_differ = true;
                    if let Some(which) = last {
                        formats[which].take_band(field);
                    }
                }
                _ => {
                    if let Some(which) = last {
                        formats[which].take_band(field);
                    }
                }
            }
        }
        if !letters::is_known(page) {
            losses.add(What::Character, How::Replaced, Place::Document);
        }

        let lines = &formats[0].lines;
        let look = Look { font: lines.font, color: lines.color, ..Look::default() };
        document.default_chars = CharProps { language: language.map(|&name| name.into()), ..look.props() };
        let paras = ParaProps {
            alignment: Some(lines.alignment),
            line_spacing: Some(LineSpacing::Exactly(length(lines.spacing()))),
            ..plain_paras()
        };
        document.default_paras = ParaProps {
            alignment: paras.alignment.filter(|&alignment| alignment != Alignment::Left),
            line_spacing: paras.line_spacing,
            ..ParaProps::default()
        };
        Ok(Reader {
            budget,
            losses,
            document,
            paras,
            fonts: vec![lines.font],
            page,
            notes,
            note_numbers: None,
            now: formats[0].clone(),
            formats,
            chosen: 0,
            columns: Columns::default(),
            next: Some(true),
            start: SectionStart::Page,
            is_first: true,
            had: [[false; 3]; 2],
            item: 0,
        })
    }

    fn lose(&mut self, what: What, how: How, place: usize) {
        self.losses.add(what, how, Place::Byte(place as u64));
    }

    /// Reads the units of text one after another.
    fn units(&mut self, file: &File<'a>) -> Result<(), Error> {
        let mut flow = Flow::new(Where::Body, self.now.lines.clone(), self.page);
        let mut next = self.now.clone();
        let mut is_text = false;
        for field in file.fields() {
            match field.kind {
                file::UNIT_PREFIX => {
                    is_text =
                        field.bytes.first_chunk::<6>().is_none_or(|name| !self.notes.contains_key(name));
                    if flow.skipped.take().is_some() {
                        self.lose(What::Damage, How::Dropped, field.place);
                    }
                }
                file::TO_PRIMARY | file::TO_ALTERNATE if is_text => {
                    self.chosen = usize::from(field.kind == file::TO_ALTERNATE);
                    next = self.formats[self.chosen].clone();
                    self.next = Some(true);
                }
                file::BACK_TO_FORMAT if is_text => {
                    next = self.formats[self.chosen].clone();
                    next.number = None;
                    self.next = Some(false);
                }
                file::UNIT_FORMAT if is_text => {
                    next = self.formats[self.chosen].clone();
                    next.number = None;
                    (next.header, next.footer) = Default::default();
                    next.take(field);
                    self.next = Some(true);
                }
                file::BODY if is_text => {
                    if let Some(is_first) = self.next.take() {
                        self.begin_section(&mut flow, &next, is_first)?;
                    }
                    self.text(&mut flow, field.place, field.bytes)?;
                }
                _ if is_text => _ = next.take_band(field),
                _ => {}
            }
        }
        self.finish(&mut flow)?;
        if flow.blocks.is_empty() && self.document.sections.is_empty() {
            self.end_line(&mut flow)?;
        }
        self.end_section(&mut flow)
    }

    /// The text to come is on pages of another format.
    fn begin_section(&mut self, flow: &mut Flow, format: &Format<'a>, is_first: bool) -> Result<(), Error> {
        self.finish(flow)?;
        self.end_section(flow)?;
        (self.start, self.is_first) = (SectionStart::Page, is_first);
        self.columns = Columns::default();
        self.now = format.clone();
        flow.usual = format.lines.clone();
        flow.set_lines(format.lines.clone(), self.page);
        flow.starts = None;
        if is_first {
            flow.above += format.sinks().max(0);
            if format.sinks() < 0 || format.is_too_narrow() {
                self.lose(What::Section, How::Approximated, flow.begins);
            }
        }
        Ok(())
    }

    fn end_section(&mut self, flow: &mut Flow) -> Result<(), Error> {
        let blocks = std::mem::take(&mut flow.blocks);
        if blocks.is_empty() {
            return Ok(());
        }
        let format = self.now.clone();
        let (headers, _) = self.bands(&format, 0)?;
        let (footers, footer_lines) = self.bands(&format, 1)?;
        self.budget.memory(size_of::<Section>())?;
        let is_before = !self.document.sections.is_empty();
        let has_later =
            [&format.header, &format.footer].iter().any(|b| b.starts_later && !b.texts.is_empty());
        self.document.sections.push(Section {
            start: self.start,
            page: format.page(footer_lines),
            columns: self.columns.clone(),
            first_page: format.number.filter(|&number| self.is_first && (is_before || number != 1)),
            page_numbers: if format.is_roman { NumberKind::UpperRoman } else { NumberKind::Decimal },
            first_page_differs: self.is_first && has_later,
            headers,
            footers,
            blocks,
            ..Section::default()
        });
        self.is_first = false;
        Ok(())
    }

    /// The headers or the footers of a format, and how many lines the longest has.
    fn bands(&mut self, format: &Format<'a>, which: usize) -> Result<(Bands, usize), Error> {
        let band = if which == 0 { &format.header } else { &format.footer };
        let is_first = self.is_first && [&format.header, &format.footer].iter().any(|b| b.starts_later);
        // Lines are as the format for the whole of the document has them.
        let own = &self.formats[self.chosen].lines;
        let alignment = if own.alignment == Alignment::Justify { Alignment::Left } else { own.alignment };
        let lines = Lines { halves: 2, is_adjusted: false, alignment, ..own.clone() };
        let mut most = 0;
        let mut of = |reader: &mut Self, at: usize, without: Pages| -> Result<Option<Vec<Block>>, Error> {
            let mut flow = Flow::new(Where::Band, lines.clone(), reader.page);
            let is_shown = !(at == 1 && band.starts_later);
            for &(_, place, text) in band.texts.iter().filter(|text| is_shown && text.0 != without) {
                reader.budget.work(text.len())?;
                reader.text(&mut flow, place, text)?;
                reader.finish(&mut flow)?;
            }
            most = most.max(flow.blocks.len());
            let had = &mut reader.had[which][at];
            if flow.blocks.is_empty() {
                // One that is not there would be that of the section before.
                return Ok(had.then(|| vec![Block::Paragraph(Paragraph::default())]));
            }
            *had = true;
            Ok(Some(flow.blocks))
        };
        let has_even = self.document.even_pages_differ;
        let bands = Bands {
            other: of(self, 0, Pages::Even)?,
            first: if is_first { of(self, 1, Pages::Even)? } else { None },
            even: if has_even { of(self, 2, Pages::Odd)? } else { None },
        };
        Ok((bands, most))
    }

    /// Reads a stretch of text. The paragraph at its end can go on in the next.
    fn text(&mut self, flow: &mut Flow, start: usize, data: &[u8]) -> Result<(), Error> {
        for (at, code) in Codes::new(data) {
            let place = start + at;
            if !flow.open.is_begun {
                flow.begins = place;
            }
            if let Some(number) = flow.skipped {
                if matches!(code, Code::Long([0xd8, 0x6e], [end, ..]) if *end == number) {
                    flow.skipped = None;
                }
                continue;
            }
            if std::mem::take(&mut flow.ends_skipped_line) && code == Code::Byte(0x15) {
                continue;
            }
            self.decide(flow, code)?;
            match code {
                Code::Letters(bytes) => self.letters(flow, bytes, place)?,
                Code::Byte(byte) => self.byte(flow, byte, place)?,
                Code::Long(kind, params) => self.long(flow, kind, params, place)?,
            }
        }
        Ok(())
    }

    /// A line ended before this. The paragraph is at its end if a line begins that a program would not have begun by itself.
    fn decide(&mut self, flow: &mut Flow, code: Code<'_>) -> Result<(), Error> {
        if !flow.soft {
            return Ok(());
        }
        let ends = match code {
            Code::Letters(bytes) if letter(flow.page, bytes[0]).is_some_and(char::is_whitespace) => true,
            Code::Letters(bytes) => {
                flow.soft = false;
                // Up to a space, a hyphen or a place where a word may be parted.
                let is_end = |byte: &u8| matches!(byte, 0x40 | 0x60 | 0xca);
                let word = flow.look.font.room(bytes.split(is_end).next().unwrap_or_default());
                return flow.open.next_line(word, flow.look, flow.indent, &mut self.budget);
            }
            Code::Byte(byte) => {
                matches!(byte, 0x05 | 0x06 | 0x0d | 0x15 | 0x16 | 0x1a | 0x25 | 0x33 | 0x36 | 0x39 | 0x3a)
            }
            Code::Long(kind, _) => {
                matches!(kind, [0xd4, 0x02 | 0x04 | 0x0b | 0x0f] | [0xd2, 0x08] | [0xd8, 0x50 | 0x97 | 0x98])
            }
        };
        if ends {
            self.end_line(flow)?;
        }
        Ok(())
    }

    fn letters(&mut self, flow: &mut Flow, bytes: &[u8], place: usize) -> Result<(), Error> {
        for byte in bytes {
            // There is nothing at FF in any table.
            if *byte == 0xff {
                continue;
            }
            let found = letter(flow.page, *byte).unwrap_or_else(|| {
                self.lose(What::Character, How::Replaced, place);
                char::REPLACEMENT_CHARACTER
            });
            self.letter(flow, found, flow.look.font.room(&[*byte]), place)?;
        }
        Ok(())
    }

    fn letter(&mut self, flow: &mut Flow, letter: char, room: i64, place: usize) -> Result<(), Error> {
        if flow.open.letter(letter, flow.look, room, &mut self.budget)? == Printed::Both {
            self.lose(What::Character, How::Approximated, place);
        }
        Ok(())
    }

    fn byte(&mut self, flow: &mut Flow, byte: u8, place: usize) -> Result<(), Error> {
        let is_below = std::mem::take(&mut flow.is_below);
        let space = flow.look.font.column();
        match byte {
            // Nothing, and what fills up.
            0x00 => {}
            0x05 | 0x39 => {
                let stop = self.next_stop(flow);
                if byte == 0x05 {
                    flow.open.tab(stop, flow.look, &mut self.budget)?;
                } else {
                    flow.open.indent(stop, flow.look, &mut self.budget)?;
                    flow.indent = stop.place;
                }
            }
            0x06 | 0x33 => {
                self.end_line(flow)?;
                self.back_to_margin(flow);
            }
            0x09 => flow.look.position = moved(flow.look.position, Position::Super),
            0x38 => flow.look.position = moved(flow.look.position, Position::Sub),
            // The unit of text ends, and with it a line that is not over, unless a program ended it.
            0x0c if !flow.soft => self.finish(flow)?,
            0x0c => {}
            0x0d if is_below && !flow.open.is_begun => flow.open = Open::new(flow.indent),
            0x0d => {
                self.lose(What::ParagraphFormat, How::Approximated, place);
                self.end_line(flow)?;
            }
            0x15 if flow.lines.is_adjusted && flow.open.is_begun && flow.alignment.is_none() => {
                flow.soft = true
            }
            0x15 => self.end_line(flow)?,
            0x16 => flow.open.back(space, &mut self.budget)?,
            0x1a => flow.open.back(24, &mut self.budget)?,
            0x36 => flow.open.back(flow.look.font.room(&[0xf0]), &mut self.budget)?,
            0x23 => flow.open.underline_word(&mut self.budget)?,
            0x25 => {
                let at = flow.open.at();
                self.end_line(flow)?;
                flow.open = Open::new(at);
                flow.is_below = true;
            }
            // Where the printer waits.
            0x2f => self.lose(What::Field, How::Dropped, place),
            0x3a if flow.place != Where::Body => self.finish(flow)?,
            0x3a => {
                self.finish(flow)?;
                if flow.starts == Some(Break::Page) {
                    // A page with nothing on it.
                    self.end_line(flow)?;
                }
                self.back_to_margin(flow);
                flow.starts = Some(Break::Page);
            }
            0x3f => {
                self.lose(What::Character, How::Replaced, place);
                self.letter(flow, char::REPLACEMENT_CHARACTER, space, place)?;
            }
            _ => self.lose(What::Unknown, How::Dropped, place),
        }
        Ok(())
    }

    /// Where a tab goes from here.
    fn next_stop(&mut self, flow: &mut Flow) -> Stop {
        let column = *flow.open.column.get_or_insert(flow.look.font.column());
        let at = flow.open.at();
        let next =
            flow.lines.stops.places(column).filter(|stop| stop.place > at).min_by_key(|stop| stop.place);
        // Half an inch, as programs of today have it where nothing is said.
        next.unwrap_or(Stop { kind: 0, place: (at.div_euclid(720) + 1).saturating_mul(720) })
    }

    fn back_to_margin(&mut self, flow: &mut Flow) {
        flow.indent = 0;
        flow.open = Open::new(0);
    }

    fn long(&mut self, flow: &mut Flow, kind: [u8; 2], params: &[u8], place: usize) -> Result<(), Error> {
        let first = params.first().copied().unwrap_or(0);
        match kind {
            [0xd1, 0x01] => {
                let page = word(params, 2).filter(|&page| page != 0).unwrap_or(self.page);
                if !letters::is_known(page) && page != flow.page {
                    self.lose(What::Character, How::Replaced, place);
                }
                flow.page = page;
            }
            [0xd1, 0x05] => {
                if let Some(font) = FontId::read(params, 0) {
                    flow.look.font = font;
                }
            }
            // One letter of another table.
            [0xd1, 0x15] => {
                if let (Some(page), Some(byte)) = (word(params, 0), params.get(2)) {
                    let own = std::mem::replace(&mut flow.page, page);
                    self.letters(flow, &[*byte], place)?;
                    flow.page = own;
                }
            }
            [0xd1, 0x75] => flow.look.color = word(params, 2).and_then(formats::color),
            [0xd1, 0x8a] => flow.look.is_bold = true,
            [0xd1, 0x8e] => flow.look.is_bold = false,
            [0xd2, 0x01] => {
                flow.lines.stops = Stops::read(params);
                self.budget.memory(4 * flow.lines.stops.count())?;
            }
            // Letters can stand to the left of the margin: here they always can.
            [0xd2, 0x08] => {}
            // The number of a note stands on the line that comes, however that is.
            [0xd4, 0x02] if flow.open.has_only_number() => {}
            [0xd4, 0x02] => {
                self.finish(flow)?;
                self.back_to_margin(flow);
            }
            [0xd4, 0x05] => {
                let mut lines = flow.lines.clone();
                lines.take(params);
                flow.set_lines(lines, self.page);
            }
            [0xd4, 0x04] => {
                self.finish(flow)?;
                self.back_to_margin(flow);
                flow.set_lines(flow.usual.clone(), self.page);
            }
            [0xd4, 0x06] => {}
            [0xd4, 0x13] => flow.look.font = flow.usual.font,
            [0xd4, 0x0a] => {
                flow.look.underline = match (first, params.get(1)) {
                    (2, _) => Underline::Double,
                    (_, Some(1..)) => Underline::Words,
                    _ => Underline::Single,
                }
            }
            [0xd4, 0x0e] => flow.look.underline = Underline::None,
            [0xd4, 0x72] => {
                flow.look.strike = Strike::Single;
                if params.get(4) != Some(&0x60) {
                    self.lose(What::CharacterFormat, How::Approximated, place);
                }
            }
            [0xd4, 0x76] => flow.look.strike = Strike::None,
            [0xd4, 0x0b] => self.align_field(flow, first, word(params, 1).unwrap_or(0).into(), place)?,
            [0xd4, 0x0f] => {
                flow.alignment = match first {
                    1 => Some(Alignment::Center),
                    2 => Some(Alignment::Right),
                    _ => None,
                }
            }
            [0xd4, 0x62] => flow.is_kept = true,
            [0xd4, 0x66] => flow.is_kept = false,
            [0xd4, 0x47] => self.field(flow, FieldKind::PageNumber)?,
            // The number of the unit of text is that of the page that it was on.
            [0xd4, 0x63] => {
                self.lose(What::Field, How::Approximated, place);
                self.field(flow, FieldKind::PageNumber)?;
            }
            [0xd8, 0x92] => {
                let is_subject = first == 0 && params.get(1).is_some_and(|&flag| flag != 0);
                let kind = if is_subject { "SUBJECT" } else { "FILENAME" };
                self.field(flow, FieldKind::Word(kind.into()))?;
            }
            [0xd9, 0x88] => self.field(flow, FieldKind::Word(date(params, flow.page)))?,
            [0xd9, 0x89] => self.field(flow, FieldKind::Time)?,
            [0xd3, 0x12] => self.merge(flow, letters::name(flow.page, params), place)?,
            [0xd3, 0x07] => {
                let name = parts(params).find(|part| part.0 == 2).and_then(|(_, name)| {
                    let (&length, name) = name.split_first()?;
                    name.get(..length.into())
                });
                self.merge(flow, letters::name(flow.page, name.unwrap_or_default()), place)?;
            }
            [0xd3, 0x08] => {
                self.lose(What::Comment, How::Approximated, place);
                flow.look.is_hidden = true;
            }
            // Only pages have columns.
            [0xd8, 0x50 | 0x51] if flow.place != Where::Body => {
                self.lose(What::Section, How::Dropped, place);
            }
            [0xd8, 0x50] => self.set_columns(flow, params)?,
            [0xd8, 0x51] => {
                // One that a program put between the lines of a paragraph is where the column was full.
                if !flow.soft {
                    self.finish(flow)?;
                    flow.starts = Some(Break::Column);
                }
            }
            [0xd8, 0x6a] => {
                let (is_paragraph, number) = (first != 0, params.get(1).copied().unwrap_or(0));
                let is_field = |piece: &Piece| matches!(&piece.kind, InlineKind::Field(field) if field.result.is_empty());
                match number {
                    1 if !self.notes.is_empty() => {
                        flow.skipped = Some(number);
                        flow.ends_skipped_line = is_paragraph;
                    }
                    0xf0 if flow.open.pieces.last().is_some_and(is_field) => {
                        flow.field = Some(flow.open.pieces.len());
                    }
                    _ => {}
                }
            }
            [0xd8, 0x6e] => self.end_field(flow)?,
            [0xd8, 0x97] => {
                let count = word(params, 0).unwrap_or(0).min(200);
                self.finish(flow)?;
                flow.above += i64::from(count) * flow.lines.spacing();
            }
            [0xd8, 0x98] => self.lose(What::ParagraphFormat, How::Dropped, place),
            [0xd8, 0x9a] => self.lose(What::Header, How::Approximated, place),
            [0xd9, 0x6a] => {
                let level =
                    parts(params).find(|part| part.0 == 5).and_then(|(_, level)| level.first().copied());
                flow.level = level.filter(|level| (1..=9).contains(level));
            }
            [0xd9, 0x85] => self.note(flow, params, place)?,
            [0xd9, 0x87] => self.list_number(flow, params)?,
            // Marks for the dictionary, columns for the one who writes, how running headers end and where a word may be parted.
            [0xd4, 0x7a | 0x7e] | [0xd8, 0x62 | 0x66 | 0x82 | 0x93..=0x96 | 0x9e] => {}
            // Prompts, conditions, other files, counts, entries of an index and the like.
            [0xd3, _] | [0xd2, 0x2f] | [0xd4, 0x90] | [0xd9, 0x6b..=0x6d | 0x81 | 0x82 | 0x86] => {
                self.lose(What::Field, How::Dropped, place);
            }
            [0xd9, 0x80] => self.lose(What::Object, How::Dropped, place),
            _ => self.lose(What::Unknown, How::Dropped, place),
        }
        Ok(())
    }

    /// The text to come has its middle, its end or its point at a place.
    fn align_field(&mut self, flow: &mut Flow, kind: u8, at: i64, place: usize) -> Result<(), Error> {
        let here = if at == 0 { flow.open.at() } else { (at - 1) * flow.look.font.column() };
        let stop = Stop { kind, place: here };
        if stop.place <= 0 || !flow.open.go_to(stop, flow.look, &mut self.budget)? {
            self.lose(What::ParagraphFormat, How::Dropped, place);
        }
        Ok(())
    }

    fn field(&mut self, flow: &mut Flow, kind: FieldKind) -> Result<(), Error> {
        self.budget.memory(size_of::<Field>())?;
        flow.open.put(InlineKind::Field(Field { kind, result: Vec::new() }), flow.look, &mut self.budget)
    }

    /// Something that comes from another file, such as a name in a letter. What it is can follow as text.
    fn merge(&mut self, flow: &mut Flow, name: String, place: usize) -> Result<(), Error> {
        if name.is_empty() || name.contains(['"', '\\']) {
            self.lose(What::Field, How::Dropped, place);
            return Ok(());
        }
        let is_word = name.chars().all(|c| c.is_alphanumeric() || c == '_');
        let name = if is_word { name } else { format!("\"{name}\"") };
        self.budget.memory(name.len())?;
        self.field(flow, FieldKind::Word(format!("MERGEFIELD {name}")))
    }

    /// The text of a field is at its end: it goes into the field.
    fn end_field(&mut self, flow: &mut Flow) -> Result<(), Error> {
        let Some(from) = flow.field.take() else { return Ok(()) };
        self.join_lines(flow)?;
        if from > flow.open.pieces.len() {
            return Ok(());
        }
        let text = flow.open.pieces.split_off(from);
        let result = self.inlines(text)?;
        if let Some(Piece { kind: InlineKind::Field(field), .. }) = flow.open.pieces.last_mut() {
            field.result = result;
        }
        Ok(())
    }

    /// The lines that were read become a paragraph, or what there is of it yet.
    fn join_lines(&mut self, flow: &mut Flow) -> Result<(), Error> {
        let lines = &flow.lines;
        let mut wide = lines.right - lines.left;
        if flow.place == Where::Body {
            let count = i64::from(self.columns.count.max(1));
            wide = (wide - (count - 1) * self.columns.gap.in_units(Unit::per_inch(1440))) / count;
        }
        // Programs do not fill the last few letters of a line if a word could be parted there, or count them in another way.
        let to_spare = (lines.zone.max(5) + 2) * flow.look.font.column();
        flow.open.join_lines(wide - to_spare, to_spare, &mut self.budget)
    }

    /// Text in columns, or text in one again.
    fn set_columns(&mut self, flow: &mut Flow, params: &[u8]) -> Result<(), Error> {
        let mut columns = Columns::default();
        let mut widths = &[][..];
        for (number, value) in parts(params) {
            match (number, value) {
                (2, &[count, ..]) => columns.count = u16::from(count).clamp(1, 20),
                (3, _) => columns.gap = length(word(value, 0).map_or(720, i64::from).min(7200)),
                (5, _) => widths = value.get(3..).unwrap_or_default().as_chunks::<6>().0,
                _ => {}
            }
        }
        if widths.len() == usize::from(columns.count) {
            let width = |all: &[u8; 6]| length(i64::from(u16::from_be_bytes([all[2], all[3]])).max(144));
            let gap = columns.gap;
            self.budget.memory(size_of_val(widths))?;
            columns.uneven = widths.iter().map(|all| Column { width: width(all), gap }).collect();
            if let Some(last) = columns.uneven.last_mut() {
                last.gap = Length::ZERO;
            }
        }
        if columns.count == 1 {
            columns = Columns::default();
        }
        self.finish(flow)?;
        if columns != self.columns {
            if !flow.blocks.is_empty() {
                self.end_section(flow)?;
                self.start = SectionStart::Continuous;
            }
            self.columns = columns;
        }
        Ok(())
    }

    /// The number of an item, which nothing but this code stands for.
    fn list_number(&mut self, flow: &mut Flow, params: &[u8]) -> Result<(), Error> {
        let mut after = String::new();
        for (number, value) in parts(params) {
            match (number, value) {
                (3, &[2, high, low]) => self.item = u16::from_be_bytes([high, low]).into(),
                (3, _) => self.item += 1,
                (6, _) => after = letters::name(flow.page, value),
                _ => {}
            }
        }
        let text = format!("{}{after} ", self.item);
        for letter in text.chars() {
            self.letter(flow, letter, flow.look.font.column(), 0)?;
        }
        Ok(())
    }

    /// The mark of a note. Its text is a unit of its own.
    fn note(&mut self, flow: &mut Flow, params: &[u8], place: usize) -> Result<(), Error> {
        let mut texts = None;
        let (mut mode, mut value) = (1, &[][..]);
        for (number, part) in parts(params) {
            match (number, part) {
                // The code that includes a unit of text, with the number of that unit.
                (8, _) => {
                    let unit = parts(part.get(4..).unwrap_or_default()).find(|part| part.0 == 4);
                    let name = unit.and_then(|(_, name)| name.first_chunk::<6>());
                    texts = name.and_then(|name| self.notes.get(name)).cloned();
                }
                (5, &[kind, ref rest @ ..]) => (mode, value) = (kind, rest),
                _ => {}
            }
        }
        let Some(texts) = texts.filter(|_| flow.place == Where::Body) else {
            self.lose(What::Note, How::Dropped, place);
            return Ok(());
        };
        let value = letters::name(flow.page, value);
        let own = value.parse::<u32>().ok().filter(|_| mode == 2);
        let [next, by_itself] = self.note_numbers.unwrap_or_else(|| {
            let start = own.unwrap_or(1);
            self.document.footnotes.start = start;
            [start; 2]
        });
        let number = own.unwrap_or(next);
        let mark = if mode == 3 && !value.is_empty() {
            self.note_numbers = Some([next, by_itself]);
            Some(value)
        } else {
            let is_same = number == by_itself;
            self.note_numbers = Some([number.saturating_add(1), by_itself + u32::from(is_same)]);
            (!is_same).then(|| number.to_string())
        };

        let mut inner = Flow::new(Where::Note, flow.usual.clone(), self.page);
        let high = Look { position: Position::Super, ..flow.look };
        inner.open.put(InlineKind::NoteNumber, Look { font: inner.look.font, ..high }, &mut self.budget)?;
        for (place, text) in texts {
            self.budget.work(text.len())?;
            self.text(&mut inner, place, text)?;
        }
        self.finish(&mut inner)?;
        // The lines that end the text.
        let is_blank = |block: &Block| matches!(block, Block::Paragraph(paragraph) if paragraph.is_empty());
        while inner.blocks.len() > 1 && inner.blocks.last().is_some_and(is_blank) {
            inner.blocks.pop();
        }
        self.budget.memory(size_of::<Note>())?;
        let id = NoteId(u32::try_from(self.document.notes.len()).unwrap_or(u32::MAX));
        self.document.notes.push(Note {
            mark: mark.map(Into::into),
            blocks: inner.blocks,
            ..Note::default()
        });
        flow.open.put(InlineKind::Note(id), high, &mut self.budget)
    }

    /// Ends the line if something is on it.
    fn finish(&mut self, flow: &mut Flow) -> Result<(), Error> {
        if flow.open.is_begun { self.end_line(flow) } else { Ok(()) }
    }

    /// Ends the line, and with it a paragraph.
    fn end_line(&mut self, flow: &mut Flow) -> Result<(), Error> {
        flow.soft = false;
        self.join_lines(flow)?;
        if flow.field.take().is_some() {
            // It goes on in the next paragraph, which a field cannot.
            self.lose(What::Field, How::Approximated, flow.begins);
        }
        let mut open = std::mem::replace(&mut flow.open, Open::new(flow.indent));
        if let Some(kind) = flow.starts.take_if(|kind| *kind == Break::Column) {
            open.pieces.insert(0, Piece { look: flow.look, kind: InlineKind::Break(kind) });
        }
        let lines = &flow.lines;
        // The margins of the page are those of its format.
        let from = lines.left - self.now.lines.left;
        let spacing = length(lines.spacing());
        let is_high = open.largest() > spacing;
        let is_stretched = lines.alignment == Alignment::Justify && !lines.is_adjusted;
        let alignment = if is_stretched { Alignment::Left } else { lines.alignment };
        let has_tab = open.pieces.iter().any(|piece| piece.kind == InlineKind::Tab);
        if open.stops.iter().any(|stop| stop.kind == 5) {
            self.losses.add(What::ParagraphFormat, How::Approximated, Place::Byte(flow.begins as u64));
        }
        if lines.has_numbers && flow.place == Where::Body {
            self.losses.add(What::ParagraphFormat, How::Dropped, Place::Byte(flow.begins as u64));
        }
        let all = ParaProps {
            alignment: Some(flow.alignment.take().unwrap_or(alignment)),
            left: Some(length(from + flow.indent)),
            right: Some(length(self.now.lines.right - lines.right)),
            first_line: Some(length(open.start - flow.indent)),
            above: Some(length(std::mem::take(&mut flow.above))),
            line_spacing: Some(if is_high {
                LineSpacing::AtLeast(spacing)
            } else {
                LineSpacing::Exactly(spacing)
            }),
            tabs: Some(if has_tab { self.tabs(&open, lines, from)? } else { Vec::new() }),
            keep_with_next: Some(flow.is_kept),
            page_break_before: Some(flow.starts.take().is_some()),
            outline_level: Some(flow.level.take().unwrap_or(0)),
            ..ParaProps::default()
        };
        let props = all.beyond(&self.paras, &plain_paras());
        self.budget.memory(size_of::<Block>())?;
        let inlines = self.inlines(open.pieces)?;
        flow.blocks.push(Block::Paragraph(Paragraph { props, inlines, ..Paragraph::default() }));
        flow.look.position = Position::Normal;
        flow.look.is_hidden = false;
        Ok(())
    }

    /// The places of the tabs of a paragraph, whose left margin is so far from that of the page.
    fn tabs(&mut self, open: &Open, lines: &Lines, from: i64) -> Result<Vec<TabStop>, Error> {
        let mut stops = open.stops.clone();
        if !open.has_own_stop {
            stops.clear();
            stops.extend(lines.stops.places(open.column.unwrap_or(144)));
        }
        self.budget.memory(stops.len() * size_of::<TabStop>())?;
        stops.sort_by_key(|stop| stop.place);
        stops.dedup_by_key(|stop| stop.place);
        let stop = |stop: Stop| TabStop {
            position: length(from + stop.place),
            kind: stop.tab_kind(),
            ..TabStop::default()
        };
        Ok(stops.into_iter().filter(|stop| stop.place > 0).map(stop).collect())
    }

    fn inlines(&mut self, pieces: Vec<Piece>) -> Result<Vec<Inline>, Error> {
        self.budget.memory(pieces.len() * size_of::<Inline>())?;
        let mut last: Option<(Look, CharProps)> = None;
        let mut all = Vec::with_capacity(pieces.len());
        for Piece { look, kind } in pieces {
            let props = match &last {
                Some((known, props)) if *known == look => props.clone(),
                _ => {
                    if !self.fonts.contains(&look.font) && self.fonts.len() < 1000 {
                        self.fonts.push(look.font);
                    }
                    let props = look.props().without(&self.document.default_chars);
                    last = Some((look, props.clone()));
                    props
                }
            };
            all.push(Inline { props, ..Inline::new(kind) });
        }
        Ok(all)
    }

    /// What is known when all of the text has been read.
    fn end(mut self) -> Result<(Document, Losses), Error> {
        let mut fonts: Vec<Font> = Vec::new();
        for font in &self.fonts {
            if !font.is_known() {
                self.losses.add(What::Font, How::Replaced, Place::Document);
            }
            let about = font.about();
            if !fonts.iter().any(|known| known.name == about.name) {
                fonts.push(about);
            }
        }
        self.document.fonts = fonts;
        Ok((self.document, self.losses))
    }
}

/// Half a line up or down from where letters stood.
fn moved(from: Position, to: Position) -> Position {
    if from == Position::Normal || from == to { to } else { Position::Normal }
}

/// What a date looks like, as a field of Word.
fn date(params: &[u8], page: u16) -> String {
    let (mut order, mut is_name) = (2, true);
    let mut between = [" ".to_owned(), " ".to_owned()];
    for (number, value) in parts(params) {
        let sign =
            || value.iter().filter_map(|&byte| letter(page, byte)).filter(|c| !matches!(c, '"' | '\\'));
        match (number, value) {
            (3, &[kind, ..]) => order = kind,
            (4, &[kind, ..]) => is_name = kind == 1,
            (5, _) => between[0] = sign().collect(),
            (6, _) => between[1] = sign().collect(),
            _ => {}
        }
    }
    let [first, second] = between;
    let (day, month, year) = if is_name { ("d", "MMMM", "yyyy") } else { ("dd", "MM", "yy") };
    let [a, b, c] = match order {
        1 => [year, month, day],
        3 => [day, month, year],
        _ => [month, day, year],
    };
    format!("DATE \\@ \"{a}{first}{b}{second}{c}\"")
}

/// What is meant where a paragraph says nothing.
fn plain_paras() -> ParaProps {
    ParaProps {
        alignment: Some(Alignment::Left),
        left: Some(Length::ZERO),
        right: Some(Length::ZERO),
        first_line: Some(Length::ZERO),
        above: Some(Length::ZERO),
        tabs: Some(Vec::new()),
        keep_with_next: Some(false),
        page_break_before: Some(false),
        outline_level: Some(0),
        ..ParaProps::default()
    }
}
