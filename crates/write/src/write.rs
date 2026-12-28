//! From a document to a file of Write.
//!
//! What Write has no place for is left out, but not the words of the text: a table's rows are lines with tabs, and notes come after
//! the paragraph that names them, or at the end.

mod bands;
mod letters;
mod ruler;
mod table;

use std::borrow::Cow;
use std::collections::HashMap;

use docmeleon_core::{Budget, Color, Error, How, Length, Limits, Losses, Place as Where, Rgb, Unit, What};
use docmeleon_packing::{charset, windows_font};
use docmeleon_text::{
    Alignment as Along, Bands, Block, Break, Capitals, Cell, CharProps, Document, Field, FieldKind, Inline,
    InlineKind, KnownFonts, LineSpacing, NoteId, NoteKind, Page, ParaProps, Paragraph, PlacedPicture,
    Position, Row, Section, SectionStart, Sides, Strike, StyleId, TabKind, TabLeader, Table, Underline,
};

use crate::file::{Alignment, Band, File, Font, Look, Paper, Parts, Ruler, Stop};
use crate::{byte, object};

/// How many tab stops Write shows, and how many twips they are apart where there are no more.
const MOST_STOPS: usize = 12;
const EACH_STOP: u16 = 720;
/// What text looks like that nothing is said of.
const USUAL_FONT: &str = "Times New Roman";
const USUAL_SIZE: u8 = 24;

/// Writes a document as a file of Write, and says what of it is not in the file. Lengths are in whole twips, which is not counted as a
/// loss.
pub fn write(document: &Document, limits: &Limits) -> Result<(File<'static>, Losses), Error> {
    let mut budget = Budget::new(limits);
    let full = document.styles_in_full(&mut budget)?;
    let mut writer = Writer {
        document,
        budget,
        losses: Losses::new(),
        full,
        page: Page::default(),
        first_left: Length::ZERO,
        first_right: Length::ZERO,
        paragraph: 0,
        depth: 0,
        written_notes: vec![false; document.notes.len()],
        notes: Vec::new(),
        end_notes: Vec::new(),
        note_counts: [0; 2],
        note_number: None,
        band: None,
        in_cell: false,
        new_page: false,
        has_body: false,
        known_fonts: document.known_fonts(),
        font_numbers: HashMap::new(),
        out: Parts::default(),
    };
    docmeleon_text::tell_absent(document, &[], &mut writer.losses, &mut writer.budget)?;
    writer.document()?;
    let file = File::from_parts(&writer.out)?;
    Ok((file, writer.losses))
}

/// Part of a paragraph.
enum Piece {
    /// Bytes in the character set of the font.
    Text(Vec<u8>, Look),
    /// A picture, as the bytes of its paragraph.
    Picture(Vec<u8>),
    /// What comes after it is on a new line.
    Line,
    /// What comes after it is on a new page.
    Page,
}

struct Writer<'a> {
    document: &'a Document,
    budget: Budget,
    losses: Losses,
    /// What each style comes to, without the document's defaults.
    full: Vec<(CharProps, ParaProps)>,
    /// The page of the section being written.
    page: Page,
    /// The margins of the first section, which are those of all of the file.
    first_left: Length,
    first_right: Length,
    paragraph: u64,
    depth: usize,
    written_notes: Vec<bool>,
    /// The notes that the paragraph being written names, with their numbers, and those that come at the end.
    notes: Vec<(NoteId, u32)>,
    end_notes: Vec<(NoteId, u32)>,
    note_counts: [u32; 2],
    /// The number of the note being written.
    note_number: Option<u32>,
    /// The header or the footer that is being written.
    band: Option<Band>,
    in_cell: bool,
    /// A new page starts with what comes next.
    new_page: bool,
    /// Something of the text itself is written.
    has_body: bool,
    known_fonts: KnownFonts<'a>,
    font_numbers: HashMap<String, u16>,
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
        self.left_out();
        let first = document.sections.first();
        self.page = first.map_or(Page::default(), |first| first.page);
        let Page { margins, gutter, .. } = self.page;
        (self.first_left, self.first_right) = (margins.left + gutter, margins.right);
        self.out.paper = self.paper(first.and_then(|first| first.first_page));
        if let Some(first) = first {
            self.band_paragraphs(first, false)?;
            self.band_paragraphs(first, true)?;
        }
        self.main()?;
        if self.written_notes.contains(&false) {
            self.lose_all(What::Note, How::Dropped);
        }
        self.finish();
        Ok(())
    }

    /// Counts what is of the document as a whole and has no place in the file.
    fn left_out(&mut self) {
        let document = self.document;
        let info = &document.info;
        let all = [&info.title, &info.subject, &info.author, &info.keywords, &info.comment];
        for _ in all.into_iter().flatten() {
            self.lose_all(What::Info, How::Dropped);
        }
        for _ in &document.styles {
            self.lose_all(What::Style, How::Dropped);
        }
        if document.mirrored_margins {
            self.lose_all(What::Section, How::Dropped);
        }
        for own in document.own.iter().chain(document.sections.iter().flat_map(|section| &section.own)) {
            if own.format != crate::NAME {
                self.lose_all(What::Own, How::Dropped);
            }
        }
        let paper = |page: &Page| (page.width, page.height, page.margins.top, page.margins.bottom);
        for (number, section) in document.sections.iter().enumerate() {
            let differs = number > 0
                && (paper(&section.page) != paper(&document.sections[0].page)
                    || section.first_page.is_some());
            if differs || section.columns.count > 1 {
                self.lose_all(What::Section, How::Dropped);
            }
        }
    }

    // The text.

    fn main(&mut self) -> Result<(), Error> {
        for (number, section) in self.document.sections.iter().enumerate() {
            self.page = section.page;
            if number > 0 {
                match section.start {
                    SectionStart::Page => self.new_page = true,
                    SectionStart::EvenPage | SectionStart::OddPage => {
                        self.new_page = true;
                        self.lose(What::Section, How::Approximated);
                    }
                    SectionStart::Continuous => {}
                    SectionStart::Column => self.lose(What::Section, How::Dropped),
                }
            }
            self.blocks(&section.blocks)?;
        }
        // Notes in notes at the end can have notes there too.
        while !self.end_notes.is_empty() {
            let notes = std::mem::take(&mut self.end_notes);
            self.write_notes(notes)?;
        }
        Ok(())
    }

    fn blocks(&mut self, blocks: &'a [Block]) -> Result<(), Error> {
        self.enter()?;
        for block in blocks {
            match block {
                Block::Paragraph(p) => self.paragraph(p)?,
                Block::Table(table) => self.table(table)?,
            }
            let notes = std::mem::take(&mut self.notes);
            self.write_notes(notes)?;
        }
        self.depth -= 1;
        Ok(())
    }

    fn write_notes(&mut self, notes: Vec<(NoteId, u32)>) -> Result<(), Error> {
        for (id, number) in notes {
            let before = self.note_number.replace(number);
            self.blocks(&self.document.notes[id.0 as usize].blocks)?;
            self.note_number = before;
        }
        Ok(())
    }

    fn paragraph(&mut self, p: &'a Paragraph) -> Result<(), Error> {
        self.budget.work(1)?;
        if p.own.iter().any(|own| own.format != crate::NAME) {
            self.lose(What::Own, How::Dropped);
        }
        let of_style = p.style.and_then(|id| Some(&self.full.get(id.0 as usize)?.1));
        let props = match of_style {
            Some(style) => p.props.over(style),
            None => p.props.clone(),
        };
        let props = props.over(&self.document.default_paras);
        self.count_paras(&props);
        if props.page_break_before == Some(true) && self.has_body {
            self.new_page = true;
        } else if props.page_break_before == Some(true) && self.band.is_some() {
            self.lose(What::ParagraphFormat, How::Dropped);
        }
        let mut pieces = Vec::new();
        self.inlines(p.typed_label(), p.style, &mut pieces)?;
        self.inlines(&p.inlines, p.style, &mut pieces)?;
        let mark = self.look(&p.mark, None, p.style, false);
        let tabs = pieces.iter().map(|piece| match piece {
            Piece::Text(text, _) => text.iter().filter(|&&b| b == byte::TAB).count(),
            _ => 0,
        });
        let mut ruler = self.ruler_of(&props, tabs.sum());
        let sizes = pieces.iter().filter_map(Piece::look).chain([mark]).map(|look| look.size);
        let size = sizes.max().unwrap_or(USUAL_SIZE);
        ruler.spacing = self.spacing(props.line_spacing.unwrap_or_default(), size);
        self.pieces(pieces, ruler, mark)?;
        self.paragraph += 1;
        Ok(())
    }

    /// Writes the pieces of a paragraph: its text, parted where a picture, a line's end or a page's end is.
    fn pieces(&mut self, pieces: Vec<Piece>, mut ruler: Ruler, mark: Look) -> Result<(), Error> {
        if pieces.len() > 1 && !pieces.iter().all(|piece| matches!(piece, Piece::Text(..))) {
            self.lose(What::ParagraphFormat, How::Approximated);
        }
        // Text without its end.
        let mut is_open = false;
        let mut needs_text = true;
        let mut last = None;
        for piece in pieces {
            match piece {
                Piece::Text(more, look) => {
                    self.budget.memory(2 * more.len())?;
                    self.budget.work(more.len())?;
                    self.before(&ruler)?;
                    self.add(&more, look)?;
                    last = Some(look);
                    (is_open, needs_text) = (true, true);
                }
                Piece::Picture(data) => {
                    if std::mem::take(&mut is_open) {
                        self.end(&ruler, last.unwrap_or(mark))?;
                    }
                    self.before(&ruler)?;
                    self.budget.memory(2 * data.len())?;
                    self.add(&data, Look { is_page_number: false, ..mark })?;
                    self.end_ruler(Ruler { is_picture: true, ..ruler.clone() })?;
                    needs_text = false;
                }
                Piece::Line | Piece::Page => {
                    let is_line = matches!(piece, Piece::Line);
                    if is_line || is_open || !self.has_body {
                        self.end(&ruler, last.unwrap_or(mark))?;
                    }
                    self.new_page |= !is_line;
                    ruler.first = 0;
                    (is_open, needs_text) = (false, true);
                }
            }
        }
        if needs_text {
            self.end(&ruler, mark)?;
        }
        Ok(())
    }

    /// Writes the page break that is due before a paragraph.
    fn before(&mut self, ruler: &Ruler) -> Result<(), Error> {
        if self.band.is_none() && std::mem::take(&mut self.new_page) {
            let look = self.out.looks.last().map_or(Look::default(), |last| last.1);
            self.add(&[byte::PAGE_BREAK], Look { is_page_number: false, ..look })?;
            self.end_ruler(ruler.clone())?;
        }
        self.has_body |= self.band.is_none();
        Ok(())
    }

    /// Adds text with one look.
    fn add(&mut self, text: &[u8], look: Look) -> Result<(), Error> {
        self.out.text.to_mut().extend_from_slice(text);
        let end = self.out.text.len();
        match self.out.looks.last_mut() {
            Some(last) if last.1 == look => last.0 = end,
            _ if text.is_empty() => {}
            _ => {
                self.budget.memory(size_of::<(usize, Look)>())?;
                self.out.looks.push((end, look));
            }
        }
        Ok(())
    }

    /// Ends a paragraph of text.
    fn end(&mut self, ruler: &Ruler, mark: Look) -> Result<(), Error> {
        self.before(ruler)?;
        self.add(b"\r\n", Look { is_page_number: false, ..mark })?;
        self.end_ruler(ruler.clone())
    }

    /// What was written since the last paragraph is one.
    fn end_ruler(&mut self, ruler: Ruler) -> Result<(), Error> {
        self.budget.memory(size_of::<(usize, Ruler)>() + ruler.stops.len() * size_of::<Stop>())?;
        self.out.rulers.push((self.out.text.len(), ruler));
        Ok(())
    }

    /// The last paragraph has no end of its own: what is said of it goes two letters beyond the text.
    fn finish(&mut self) {
        let Parts { text, looks, rulers, .. } = &mut self.out;
        let text = text.to_mut();
        let is_text = |ruler: &Ruler| !ruler.is_picture && ruler.band.is_none();
        match rulers.last_mut() {
            Some((end, ruler)) if is_text(ruler) && !self.new_page => {
                text.truncate(text.len() - 2);
                *end = text.len() + 2;
            }
            _ => {
                if std::mem::take(&mut self.new_page) {
                    text.push(byte::PAGE_BREAK);
                    rulers.push((text.len(), Ruler::default()));
                    looks.push((text.len(), Look::default()));
                }
                rulers.push((text.len() + 2, Ruler::default()));
            }
        }
        while looks.len() > 1 && looks[looks.len() - 2].0 >= text.len() {
            looks.pop();
        }
        match looks.last_mut() {
            Some(last) => last.0 = text.len(),
            None => looks.push((0, Look::default())),
        }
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
            match &inline.kind {
                InlineKind::Text(text) => {
                    self.budget.memory(text.len())?;
                    self.budget.work(4 * text.len())?;
                    self.text(text, look, out);
                }
                // In a row of a table the tabs are between the cells.
                InlineKind::Tab => add(out, if self.in_cell { b" " } else { &[byte::TAB] }, look),
                InlineKind::LineBreak if self.in_cell => add(out, b" ", look),
                InlineKind::LineBreak => out.push(Piece::Line),
                InlineKind::Break(Break::Page) if !self.in_cell && self.band.is_none() => {
                    out.push(Piece::Page);
                }
                InlineKind::Break(_) => self.lose(What::Section, How::Dropped),
                InlineKind::Note(id) => self.note(*id, look, out),
                InlineKind::NoteNumber => {
                    if let Some(number) = self.note_number {
                        add(out, number.to_string().as_bytes(), look);
                    }
                }
                InlineKind::Picture(placed) => self.picture(placed, out),
                InlineKind::Field(field) => self.field(field, look, paragraph, out)?,
                InlineKind::Bookmark(_) => {}
                _ => self.lose(What::Unknown, How::Dropped),
            }
        }
        self.depth -= 1;
        Ok(())
    }

    fn note(&mut self, id: NoteId, look: Look, out: &mut Vec<Piece>) {
        let at = id.0 as usize;
        // A note is written where it is named first.
        let (Some(note), Some(false)) = (self.document.notes.get(at), self.written_notes.get(at)) else {
            self.lose(What::Note, How::Dropped);
            return;
        };
        self.written_notes[at] = true;
        self.lose(What::Note, How::Approximated);
        let is_end = note.kind == NoteKind::Endnote;
        let count = &mut self.note_counts[usize::from(is_end)];
        *count += 1;
        let number = *count;
        // A header comes on every page, so its notes stay with it.
        let notes = if is_end && self.band.is_none() { &mut self.end_notes } else { &mut self.notes };
        notes.push((id, number));
        add(out, number.to_string().as_bytes(), look);
    }

    fn field(
        &mut self,
        field: &'a Field,
        look: Look,
        paragraph: Option<StyleId>,
        out: &mut Vec<Piece>,
    ) -> Result<(), Error> {
        // Write puts the number of the page only in headers and footers.
        if field.kind.is_page_number() && self.band.is_some() {
            if field.kind != FieldKind::PageNumber {
                self.lose(What::Field, How::Approximated);
            }
            add(out, &[byte::PAGE_NUMBER], Look { is_page_number: true, ..look });
            return Ok(());
        }
        self.lose(What::Field, if field.result.is_empty() { How::Dropped } else { How::Replaced });
        self.inlines(&field.result, paragraph, out)
    }

    fn picture(&mut self, placed: &PlacedPicture, out: &mut Vec<Piece>) {
        let picture = self.document.pictures.get(placed.picture.0 as usize);
        let found = picture.and_then(|picture| {
            let natural = object::natural_size(picture.kind, &picture.data);
            let size = [placed.width.unwrap_or(natural[0]), placed.height.unwrap_or(natural[1])];
            object::paragraph(picture.kind, &picture.data, size)
        });
        let Some((data, is_object)) = found else {
            self.lose(What::Picture, How::Dropped);
            return;
        };
        if placed.crop != Sides::default() {
            self.lose(What::Picture, How::Approximated);
        }
        self.out.has_objects |= is_object;
        out.push(Piece::Picture(data));
    }
}

impl Piece {
    fn look(&self) -> Option<Look> {
        match self {
            Piece::Text(_, look) => Some(*look),
            _ => None,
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
