//! From a document to a file of Word for DOS.
//!
//! What Word has no place for is left out, but not the words of the text: a table's rows are lines with tabs.

mod divisions;
mod letters;
mod ruler;
mod table;

use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

use docmeleon_core::{Budget, Color, Error, How, Length, Limits, Losses, Place as Where, Rgb, Unit, What};
use docmeleon_packing::charset;
use docmeleon_text::{
    Alignment as Along, Block, BorderKind, Borders, Break, CharProps, Document, Feature, Field, FieldKind,
    Inline, InlineKind, LineSpacing, NoteId, NoteKind, NumberKind, NumbersAgain, Page, ParaProps, Paragraph,
    Position, Row, Section, SectionStart, Sides, Strike, StyleId, StyleKind, TabKind, TabLeader, TabStop,
    Table, Underline,
};

use crate::file::{
    Alignment, Band, Bookmark, Capitals, Count, Division, File, Frame, FrameSides, Look, Note, Parts,
    Reference, Ruler, Stop, Summary, System,
};
use crate::{byte, names};

/// What text looks like that nothing is said of.
const USUAL_FONT: &str = "Times New Roman";
const USUAL_SIZE: Length = Length::points(12);
/// Two bytes count the pages of 128 bytes in a file, and what is said of the text needs some of them too.
const LONGEST: usize = 7 << 20;
/// How long a name can be.
const LONGEST_NAME: usize = 31;

/// Writes a document as a file of Word 5, and says what of it is not in the file. Lengths are in whole twips, which is not counted as a
/// loss.
pub fn write(document: &Document, limits: &Limits) -> Result<(File<'static>, Losses), Error> {
    let mut budget = Budget::new(limits);
    let full = document.styles_in_full(&mut budget)?;
    let mut writer = Writer {
        document,
        code_page: 437,
        is_usual: false,
        budget,
        losses: Losses::new(),
        full,
        style_numbers: Vec::new(),
        fonts: HashMap::new(),
        page: Page::default(),
        paragraph: 0,
        depth: 0,
        written_notes: vec![false; document.notes.len()],
        notes: Vec::new(),
        in_note: None,
        ends_named: None,
        band: None,
        in_cell: false,
        at_top: true,
        new_page: false,
        starts: BTreeMap::new(),
        counted: HashMap::new(),
        bands: Default::default(),
        written_bands: Default::default(),
        out: Parts::default(),
    };
    writer.document()?;
    let file = File::from_parts(&writer.out)?;
    Ok((file, writer.losses))
}

/// Part of a paragraph.
enum Piece {
    /// Bytes in the character set of the file.
    Text(Vec<u8>, Look),
    /// The place of a note.
    Note(NoteId, u8, Look),
    /// A number that Word counts.
    Count(Count<'static>, Look),
    /// A number from somewhere else.
    Reference(Reference<'static>, Look),
    /// An end of a place with a name.
    Bookmark(docmeleon_text::Bookmark),
}

struct Writer<'a> {
    document: &'a Document,
    code_page: u16,
    /// Text that the document says nothing of looks as it does where a file says nothing.
    is_usual: bool,
    budget: Budget,
    losses: Losses,
    /// What each style comes to, without the document's defaults.
    full: Vec<(CharProps, ParaProps)>,
    /// The number that Word has for each style, if it is one of Word's own.
    style_numbers: Vec<Option<u8>>,
    /// The number for each font, and whether it is told that this is another one.
    fonts: HashMap<String, (u16, bool)>,
    /// The page of the section being written.
    page: Page,
    paragraph: u64,
    depth: usize,
    written_notes: Vec<bool>,
    /// The notes that the text names, in its order; their text comes after it.
    notes: Vec<NoteId>,
    /// The note that is being written: what its number is, if it has a mark of its own.
    in_note: Option<Option<&'a str>>,
    /// Where the notes of the section are, as the first of them says.
    ends_named: Option<NoteKind>,
    /// The header or the footer that is being written.
    band: Option<Band>,
    in_cell: bool,
    /// What comes next starts a page already.
    at_top: bool,
    /// A new page starts with what comes next.
    new_page: bool,
    /// Where the places with names start that have not ended yet.
    starts: BTreeMap<Arc<str>, usize>,
    /// What Word's own numbers have come to.
    counted: HashMap<Vec<u8>, u16>,
    /// The headers and footers that the document has where the writer is, and those that the file has.
    bands: divisions::State<'a>,
    written_bands: divisions::State<'a>,
    out: Parts<'static>,
}

impl<'a> Writer<'a> {
    fn lose(&mut self, what: What, how: How) {
        self.losses.add(what, how, Where::Paragraph(self.paragraph));
    }

    fn lose_all(&mut self, what: What, how: How) {
        self.losses.add(what, how, Where::Document);
    }

    fn enter(&mut self) -> Result<(), Error> {
        self.depth += 1;
        self.budget.depth(self.depth)
    }

    fn document(&mut self) -> Result<(), Error> {
        let document = self.document;
        let has = [
            Feature::Borders,
            Feature::Bookmarks,
            Feature::PageNumbers,
            Feature::NoteMarks,
            Feature::NoteNumbers,
        ];
        docmeleon_text::tell_absent(document, &has, &mut self.losses, &mut self.budget)?;
        self.code_page = letters::code_page(document, &mut self.budget)?;
        self.out.code_page = self.code_page;
        self.out.widow_control = document.default_paras.widow_control == Some(true);
        self.out.default_tab = document
            .default_tab
            .and_then(|tab| u16::try_from(tab.in_units(Unit::TWIP)).ok())
            .filter(|tab| (1..0x7fff).contains(tab))
            .unwrap_or(720);
        self.summary();
        for style in &document.styles {
            let number = names::style_number(&style.name)
                .filter(|&number| (number < names::PLAIN_PARAS) == (style.kind == StyleKind::Character));
            if number.is_none() {
                self.losses.add(What::Style, How::Dropped, Where::Document);
            }
            self.style_numbers.push(number);
        }
        for own in document.own.iter().chain(document.sections.iter().flat_map(|section| &section.own)) {
            if own.format != crate::NAME {
                self.lose_all(What::Own, How::Dropped);
            }
        }
        let usual = self.look(&CharProps::default(), None, None, false);
        self.is_usual = usual == Look::default()
            && self.ruler(&Paragraph::default(), Look::default().size) == Ruler::default();
        for number in 0..document.sections.len() {
            self.section(number)?;
        }
        if document.sections.is_empty() {
            self.end(&Ruler::default(), Look::default())?;
        }
        self.note_numbers();
        self.write_notes()?;
        if self.written_notes.contains(&false) {
            self.lose_all(What::Note, How::Dropped);
        }
        for _ in 0..self.starts.len() {
            self.lose_all(What::Bookmark, How::Dropped);
        }
        Ok(())
    }

    fn summary(&mut self) {
        let info = &self.document.info;
        if info.subject.is_some() {
            self.lose_all(What::Info, How::Dropped);
        }
        let mut said = |text: &Option<String>, most: usize| {
            let text = text.as_deref().unwrap_or_default();
            let mut bytes = Vec::new();
            let mut worst: Option<How> = None;
            for c in text.chars() {
                let how = letters::plain(c, self.code_page, &mut bytes);
                worst = [worst, how].into_iter().flatten().min();
            }
            if bytes.len() > most {
                bytes.truncate(most);
                worst = Some(How::Dropped);
            }
            if let Some(how) = worst {
                self.losses.add(What::Info, how, Where::Document);
            }
            bytes.into()
        };
        self.out.summary = Summary {
            title: said(&info.title, 40),
            author: said(&info.author, 40),
            keywords: said(&info.keywords, 80),
            comment: said(&info.comment, 220),
            ..Summary::default()
        };
    }

    /// Word counts the notes of each division from 1.
    fn note_numbers(&mut self) {
        let document = self.document;
        for (kind, numbers) in
            [(NoteKind::Footnote, &document.footnotes), (NoteKind::Endnote, &document.endnotes)]
        {
            let notes = self.notes.iter().zip(&self.out.notes);
            let counted = notes.filter(|(id, _)| {
                let note = &document.notes[id.0 as usize];
                note.kind == kind && note.mark.is_none()
            });
            let divisions = &self.out.divisions;
            let mut places = counted.map(|(_, note)| divisions.partition_point(|(end, _)| *end <= note.at));
            let Some(first) = places.next() else { continue };
            let is_again = numbers.again == NumbersAgain::Page
                || numbers.again == NumbersAgain::Never && places.any(|place| place != first);
            if is_again || numbers.kind != NumberKind::Decimal || numbers.start != 1 {
                self.lose_all(What::Note, How::Approximated);
            }
        }
    }

    /// Writes the text of the notes, and of those that they name.
    fn write_notes(&mut self) -> Result<(), Error> {
        let mut number = 0;
        while let Some(&id) = self.notes.get(number) {
            let note = &self.document.notes[id.0 as usize];
            let start = self.out.text.len();
            self.in_note = Some(note.mark.as_deref());
            self.blocks(&note.blocks)?;
            if self.out.text.len() == start {
                self.end(&Ruler::default(), Look::default())?;
            }
            self.out.notes[number].text = start;
            number += 1;
        }
        self.in_note = None;
        Ok(())
    }

    fn blocks(&mut self, blocks: &'a [Block]) -> Result<(), Error> {
        self.enter()?;
        for block in blocks {
            match block {
                Block::Paragraph(p) => self.paragraph(p)?,
                Block::Table(table) => self.table(table)?,
            }
        }
        self.depth -= 1;
        Ok(())
    }

    fn paragraph(&mut self, p: &'a Paragraph) -> Result<(), Error> {
        self.budget.work(1)?;
        if p.own.iter().any(|own| own.format != crate::NAME) {
            self.lose(What::Own, How::Dropped);
        }
        let of_style =
            p.style.and_then(|id| self.full.get(id.0 as usize)).and_then(|full| full.1.page_break_before);
        if p.props.page_break_before.or(of_style) == Some(true) {
            match self.band.is_some() || self.in_note.is_some() {
                true => self.lose(What::ParagraphFormat, How::Dropped),
                false => self.new_page = !self.at_top,
            }
        }
        let mut pieces = Vec::new();
        self.inlines(p.typed_label(), p.style, &mut pieces)?;
        self.inlines(&p.inlines, p.style, &mut pieces)?;
        let mark = self.look(&p.mark, None, p.style, false);
        let ruler = self.ruler(p, biggest(&pieces));
        self.pieces(pieces, &ruler, mark)?;
        self.paragraph += 1;
        Ok(())
    }

    /// Writes a paragraph with these pieces.
    fn pieces(&mut self, mut pieces: Vec<Piece>, ruler: &Ruler, mark: Look) -> Result<(), Error> {
        self.settle_lines(&mut pieces)?;
        if std::mem::take(&mut self.new_page) {
            let first = pieces.iter().find_map(Piece::look).unwrap_or(mark);
            self.add(&[byte::PAGE_BREAK], Look { is_special: false, ..first })?;
        }
        for piece in pieces {
            match piece {
                Piece::Text(text, look) => {
                    self.budget.memory(2 * text.len())?;
                    self.budget.work(text.len())?;
                    self.add(&text, look)?;
                }
                Piece::Note(id, byte, look) => {
                    self.notes.push(id);
                    self.out.notes.push(Note { at: self.out.text.len(), text: 0 });
                    self.add(&[byte], look)?;
                }
                Piece::Count(count, look) => {
                    self.out.counts.push(Count { at: self.out.text.len(), ..count });
                    self.add(&[byte::COUNT], look)?;
                }
                Piece::Reference(reference, look) => {
                    self.out.references.push(Reference { at: self.out.text.len(), ..reference });
                    self.add(&[byte::REFERENCE], look)?;
                }
                Piece::Bookmark(docmeleon_text::Bookmark::Start(name)) => {
                    let start = self.out.text.len();
                    if self.starts.insert(name, start).is_some() {
                        self.lose(What::Bookmark, How::Dropped);
                    }
                }
                Piece::Bookmark(docmeleon_text::Bookmark::End(name)) => {
                    // Word has no two with the same name.
                    let bytes = self.name(&name);
                    match self.starts.remove(&name).zip(bytes) {
                        Some((start, name)) => {
                            self.budget.memory(size_of::<Bookmark<'_>>() + name.len())?;
                            let end = self.out.text.len();
                            self.out.bookmarks.push(Bookmark { name: name.into(), start, end });
                        }
                        None => self.lose(What::Bookmark, How::Dropped),
                    }
                }
            }
        }
        self.end(ruler, mark)
    }

    /// Adds text with one look.
    fn add(&mut self, text: &[u8], look: Look) -> Result<(), Error> {
        self.out.text.to_mut().extend_from_slice(text);
        let end = self.out.text.len();
        if end > LONGEST {
            return Err(Error::DoesNotFit(What::Character));
        }
        match self.out.looks.last_mut() {
            Some(last) if last.1 == look => last.0 = end,
            _ if text.is_empty() => {}
            _ => {
                self.budget.memory(2 * size_of::<(usize, Look)>())?;
                self.out.looks.push((end, look));
            }
        }
        Ok(())
    }

    /// Ends a paragraph.
    fn end(&mut self, ruler: &Ruler, mark: Look) -> Result<(), Error> {
        self.add(b"\r\n", mark)?;
        self.at_top &= self.band.is_some();
        self.budget.memory(2 * size_of::<(usize, Ruler)>() + ruler.stops.len() * size_of::<Stop>())?;
        self.out.rulers.push((self.out.text.len(), Ruler { band: self.band, ..ruler.clone() }));
        Ok(())
    }

    fn inlines(
        &mut self,
        inlines: &'a [Inline],
        paragraph: Option<StyleId>,
        out: &mut Vec<Piece>,
    ) -> Result<(), Error> {
        self.enter()?;
        for inline in inlines {
            self.budget.work(1)?;
            if inline.own.iter().any(|own| own.format != crate::NAME) {
                self.lose(What::Own, How::Dropped);
            }
            let look = self.look(&inline.props, inline.style, paragraph, true);
            let is_apart = self.band.is_some() || self.in_cell || self.in_note.is_some();
            match &inline.kind {
                InlineKind::Text(text) => {
                    self.budget.memory(text.len())?;
                    self.budget.work(4 * text.len())?;
                    self.text(text, look, out);
                }
                // In a row of a table the tabs are between the cells.
                InlineKind::Tab => add(out, if self.in_cell { b" " } else { b"\t" }, look),
                InlineKind::LineBreak if self.in_cell => add(out, b" ", look),
                InlineKind::LineBreak => add(out, &[byte::LINE], look),
                InlineKind::Break(_) if is_apart => self.lose(What::Section, How::Dropped),
                InlineKind::Break(Break::Page) => add(out, &[byte::PAGE_BREAK], look),
                InlineKind::Break(Break::Column) => add(out, &[byte::COLUMN_BREAK], look),
                InlineKind::Note(id) => self.note(*id, look, out),
                InlineKind::NoteNumber => match self.in_note {
                    Some(None) => add(out, &[byte::NOTE], Look { is_special: true, ..look }),
                    Some(Some(mark)) => self.text(mark, look, out),
                    None => self.lose(What::Note, How::Dropped),
                },
                InlineKind::Picture(_) => self.lose(What::Picture, How::Dropped),
                InlineKind::Field(field) => self.field(field, look, paragraph, out)?,
                InlineKind::Bookmark(bookmark) => out.push(Piece::Bookmark(bookmark.clone())),
                _ => self.lose(What::Unknown, How::Dropped),
            }
        }
        self.depth -= 1;
        Ok(())
    }

    fn note(&mut self, id: NoteId, look: Look, out: &mut Vec<Piece>) {
        let at = id.0 as usize;
        // A note is written where it is named first. Word has none in headers and footers, and none in notes.
        let is_apart = self.band.is_some() || self.in_note.is_some();
        let (Some(note), Some(false), false) =
            (self.document.notes.get(at), self.written_notes.get(at), is_apart)
        else {
            self.lose(What::Note, How::Dropped);
            return;
        };
        self.written_notes[at] = true;
        // All notes of a file are in the same place here.
        if *self.ends_named.get_or_insert(note.kind) != note.kind {
            self.lose(What::Note, How::Approximated);
        }
        let Some(mark) = &note.mark else {
            out.push(Piece::Note(id, byte::NOTE, Look { is_special: true, ..look }));
            return;
        };
        // The first letter of a mark is where the note is.
        let mut pieces = Vec::new();
        self.text(mark, look, &mut pieces);
        let mut pieces = pieces.into_iter();
        match pieces.next() {
            Some(Piece::Text(text, look)) => {
                out.push(Piece::Note(id, text[0], look));
                add(out, &text[1..], look);
                pieces.for_each(|piece| {
                    if let Piece::Text(text, look) = piece {
                        add(out, &text, look)
                    }
                });
            }
            _ => out.push(Piece::Note(id, b' ', look)),
        }
    }

    fn field(
        &mut self,
        field: &'a Field,
        look: Look,
        paragraph: Option<StyleId>,
        out: &mut Vec<Piece>,
    ) -> Result<(), Error> {
        let code = match &field.kind {
            FieldKind::PageNumber => byte::PAGE_NUMBER,
            FieldKind::Date => byte::DATE,
            FieldKind::Time => byte::TIME,
            kind if kind.is_page_number() => {
                self.lose(What::Field, How::Approximated);
                byte::PAGE_NUMBER
            }
            _ => {
                if let FieldKind::Word(instruction) = &field.kind
                    && let Some(piece) = self.counted(instruction, Look { is_special: true, ..look })
                {
                    out.push(piece);
                    return Ok(());
                }
                self.lose(What::Field, if field.result.is_empty() { How::Dropped } else { How::Replaced });
                return self.inlines(&field.result, paragraph, out);
            }
        };
        add(out, &[code], Look { is_special: true, ..look });
        Ok(())
    }

    /// A name of a place or of what is counted, if Word can have it.
    fn name(&self, name: &str) -> Option<Vec<u8>> {
        let name: Option<Vec<u8>> = name.chars().map(|c| charset::encode_dos(self.code_page, c)).collect();
        name.filter(|name| (1..=LONGEST_NAME).contains(&name.len()))
    }

    /// The number that a field of later Words shows, if this one can count it.
    fn counted(&mut self, instruction: &str, look: Look) -> Option<Piece> {
        let mut words = instruction.split_whitespace();
        let kind = words.next()?.to_ascii_uppercase();
        let name = self.name(words.next().filter(|word| !word.starts_with('\\'))?)?;
        let (mut place, mut value, mut is_hidden) = (None, None, false);
        while let Some(word) = words.next() {
            match word.strip_prefix('\\') {
                Some("*") => {
                    let format = words.next()?.to_ascii_uppercase();
                    matches!(&format[..], "ARABIC" | "MERGEFORMAT").then_some(())?;
                }
                Some("h") => is_hidden = true,
                Some(switch) => value = Some(switch.strip_prefix('r')?.parse::<u16>().ok()?),
                None if place.is_none() => place = Some(self.name(word)?),
                None => return None,
            }
        }
        let reference = |name: Vec<u8>, bookmark: Vec<u8>| {
            Piece::Reference(Reference { at: 0, name: name.into(), bookmark: bookmark.into() }, look)
        };
        // Whether the number leads to its place when it is clicked matters to no paper.
        match (&kind[..], place, value) {
            ("PAGEREF", None, None) => return Some(reference(b"page".to_vec(), name)),
            ("NOTEREF", None, None) => return Some(reference(b"footnote".to_vec(), name)),
            ("SEQ", Some(place), None) if !is_hidden => return Some(reference(name, place)),
            ("SEQ", None, _) if is_hidden || value.is_none() => {}
            _ => return None,
        }
        let last = self.counted.get(&name).copied().unwrap_or(0);
        let value_here = value.unwrap_or(last.saturating_add(1)).min(0x1fff);
        self.counted.insert(name.clone(), value_here);
        let action = if value.is_some() { 2 } else { u8::from(is_hidden) };
        Some(Piece::Count(Count { at: 0, name: name.into(), value: value_here, action }, look))
    }
}

/// The size of the biggest letters in these pieces, as the reader sees it.
fn biggest(pieces: &[Piece]) -> u8 {
    let is_page =
        |piece: &&Piece| matches!(piece, Piece::Text(text, _) if text.iter().all(|&b| b == byte::PAGE_BREAK));
    let looks = pieces.iter().filter(|piece| !is_page(piece)).filter_map(Piece::look);
    looks.map(|look| look.size).max().unwrap_or(0)
}

impl Piece {
    fn look(&self) -> Option<Look> {
        match self {
            Piece::Text(_, look)
            | Piece::Note(_, _, look)
            | Piece::Count(_, look)
            | Piece::Reference(_, look) => Some(*look),
            Piece::Bookmark(_) => None,
        }
    }
}

/// Adds text to the pieces, to the last one if it looks the same.
fn add(out: &mut Vec<Piece>, letters: &[u8], look: Look) {
    match out.last_mut() {
        Some(Piece::Text(text, last)) if *last == look => text.extend_from_slice(letters),
        _ if letters.is_empty() => {}
        _ => out.push(Piece::Text(letters.to_vec(), look)),
    }
}
