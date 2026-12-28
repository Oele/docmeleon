//! From a document to a MacWrite file.
//!
//! What MacWrite has no place for is left out, but not the words of the text: a table's rows are lines with tabs, and notes
//! come after the paragraph that names them, or at the end.

mod bands;
mod letters;
mod ruler;
mod table;

use std::borrow::Cow;

use docmeleon_core::{Budget, Color, Error, How, Length, Limits, Losses, Place as Where, Rgb, Unit, What};
use docmeleon_packing::{mac_font as fonts, print_record};
use docmeleon_text::{
    Alignment as Along, Bands, Block, Break, Capitals, Cell, CharProps, Document, Field, FieldKind, Inline,
    InlineKind, LineSpacing, Lines, NoteId, NoteKind, Page, ParaProps, Paragraph, PictureKind, PlacedPicture,
    Position, Row, Section, SectionStart, Sides, Strike, StyleId, TabKind, TabLeader, Table, Underline,
};

use crate::file::{
    Alignment, Content, File, Icons, Item, Look, Parts, Picture, Place, Ruler, STYLE_BOLD, Text, Window,
};
use crate::place::{self, ROOM};
use crate::read::{RECORD, starts};
use crate::record::{ORIGIN, Paper};

/// How long an item's text is at most, and how many looks it has: the length of the item is a word.
const MOST_TEXT: usize = 30_000;
const MOST_LOOKS: usize = 5000;

/// A ruler's tab stops.
const MOST_TABS: usize = 10;

/// Writes a document as a MacWrite file, and says what of it is not in the file. Places are in whole dots of the printer, which is
/// not counted as a loss.
pub fn write(document: &Document, limits: &Limits) -> Result<(File<'static>, Losses), Error> {
    let mut budget = Budget::new(limits);
    let full = document.styles_in_full(&mut budget)?;
    let mut writer = Writer {
        document,
        budget,
        losses: Losses::new(),
        full,
        across: Unit::POINT,
        page: Page::default(),
        paragraph: 0,
        depth: 0,
        written_notes: vec![false; document.notes.len()],
        notes: Vec::new(),
        end_notes: Vec::new(),
        note_counts: [0; 2],
        note_number: None,
        in_band: false,
        in_cell: false,
        out: Out::default(),
    };
    docmeleon_text::tell_absent(document, &[], &mut writer.losses, &mut writer.budget)?;
    let parts = writer.document()?;
    let file = File::from_parts(&parts)?;
    Ok((file, writer.losses))
}

/// Part of a line of text.
enum Piece {
    /// Bytes of Mac OS Roman, or codes that the font shows.
    Text(Vec<u8>, Look),
    /// The page number, the date or the time.
    Icon(usize, Look),
    Picture {
        width: i32,
        height: i32,
        data: std::sync::Arc<[u8]>,
    },
    /// What comes after it is on a new line.
    Line,
    /// What comes after it is on a new page.
    Page,
}

/// A line of text: its bytes, its looks with where each starts, and its icons with where they are.
#[derive(Default)]
struct Line {
    text: Vec<u8>,
    looks: Vec<(usize, Look)>,
    icons: Vec<(usize, usize)>,
}

impl Line {
    /// What comes next looks like this.
    fn look(&mut self, look: Look) {
        if self.looks.last().is_none_or(|last| last.1 != look) {
            self.looks.push((self.text.len(), look));
        }
    }
}

/// The window that is being written.
#[derive(Default)]
struct Out {
    items: Vec<Item<'static>>,
    icons: Icons,
    /// The last ruler.
    ruler: Option<Ruler>,
    /// How far down the page the next item is, where a page's text starts, and where it ends.
    top: i32,
    start: i32,
    end: i32,
    page: u8,
    /// A new page starts with what comes next.
    new_page: bool,
}

struct Writer<'a> {
    document: &'a Document,
    budget: Budget,
    losses: Losses,
    /// What each style comes to, without the document's defaults.
    full: Vec<(CharProps, ParaProps)>,
    /// The printer's dots.
    across: Unit,
    /// The page of the section being written.
    page: Page,
    paragraph: u64,
    depth: usize,
    written_notes: Vec<bool>,
    /// The notes that the paragraph being written names, with their numbers, and those that come at the end.
    notes: Vec<(NoteId, u32)>,
    end_notes: Vec<(NoteId, u32)>,
    note_counts: [u32; 2],
    /// The number of the note being written.
    note_number: Option<u32>,
    in_band: bool,
    in_cell: bool,
    out: Out,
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

    fn document(&mut self) -> Result<Parts<'static>, Error> {
        let document = self.document;
        self.left_out();
        let nothing = Section::default();
        let first = document.sections.first().unwrap_or(&nothing);
        self.page = first.page;
        let (header, footer) = (self.band(|section| &section.headers), self.band(|section| &section.footers));
        let title_page = self.title_page(first, [header, footer]);
        let record = self.record(first, [header.is_some(), footer.is_some()]);

        let (header_window, header_height) = self.band_window(header, true)?;
        let (footer_window, footer_height) = self.band_window(footer, false)?;
        let main = self.main(header_height, footer_height)?;
        let first_page = first.first_page.unwrap_or(1);
        if first_page > i16::MAX as u32 {
            self.lose_all(What::Section, How::Dropped);
        }
        if self.written_notes.contains(&false) {
            self.lose_all(What::Note, How::Dropped);
        }
        Ok(Parts {
            main,
            header: header_window,
            footer: footer_window,
            has_header: header.is_some(),
            has_footer: footer.is_some(),
            title_page,
            first_page: i16::try_from(first_page).unwrap_or(1),
            record: Cow::Owned(record),
            damaged: 0,
        })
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

    // Windows and their items.

    fn start(&mut self, start: i32, end: i32) {
        self.out = Out { top: start, start, end, page: 1, ..Out::default() };
    }

    /// The window that was written. Its last text has no carriage return.
    fn finish(&mut self) -> Window<'static> {
        let has_text = self.out.items.iter().any(|item| !matches!(item.content, Content::Ruler(_)));
        if !has_text || self.out.new_page {
            let ruler = self.ruler_of(&ParaProps::default(), 0);
            self.line(Line::default(), Some(first_look()), &ruler);
        }
        let Out { mut items, icons, .. } = std::mem::take(&mut self.out);
        if let Some(Item { content: Content::Text(text), .. }) = items.last_mut() {
            text.text.pop();
        }
        Window { items, icons }
    }

    fn item(&mut self, height: i32, content: Content<'static>) {
        let out = &mut self.out;
        if out.top >= out.end {
            // MacWrite works out itself where pages end; this is about there.
            (out.page, out.top) = (out.page.saturating_add(1), out.start);
        }
        let top = out.top.clamp(0, i16::MAX.into()) as i16;
        out.items.push(Item {
            height: height.clamp(0, i16::MAX.into()) as u16,
            top,
            page: out.page,
            content,
        });
        out.top = out.top.saturating_add(height);
    }

    /// Writes the page break that is due, and a ruler if it is another than the last one.
    fn before(&mut self, ruler: &Ruler, is_text: bool) {
        // A text can have an alignment of its own.
        let holds = |last: &Ruler| {
            let alignment = if is_text { last.alignment } else { ruler.alignment };
            *last == Ruler { alignment, ..ruler.clone() }
        };
        let is_first = self.out.ruler.is_none();
        if is_first {
            self.item(0, Content::Ruler(ruler.clone()));
            self.out.ruler = Some(ruler.clone());
        }
        if std::mem::take(&mut self.out.new_page) {
            self.item(1, Content::PageBreak);
            (self.out.page, self.out.top) = (self.out.page.saturating_add(1), self.out.start);
        }
        if !self.out.ruler.as_ref().is_some_and(holds) {
            self.item(0, Content::Ruler(ruler.clone()));
            self.out.ruler = Some(ruler.clone());
        }
    }

    /// Writes a text of one paragraph.
    fn text_item(&mut self, line: &Line, ruler: &Ruler) {
        let Line { text, looks, icons } = line;
        self.before(ruler, true);
        let last = self.out.ruler.as_ref().map(|ruler| ruler.alignment);
        let alignment = Some(ruler.alignment).filter(|&own| last != Some(own));
        let look_at = |at: usize| {
            let count = looks.partition_point(|look| look.0 <= at);
            looks.get(count.saturating_sub(1)).map_or(first_look(), |look| look.1)
        };
        let size = looks.iter().map(|look| look.1.size).max().unwrap_or(12);
        let height = place::line_height(size, ruler);
        let places = place::places(text, look_at, ruler, ruler.alignment);
        // About how many lines it takes.
        let wide = (i32::from(ruler.right) - i32::from(ruler.left)).max(place::LEAST_WIDE);
        let long = places[text.len()].saturating_sub(places[0]).max(1);
        let lines = ((long + wide - 1) / wide).clamp(1, 1000);
        for &(icon, at) in icons {
            let past = (places[at] - i32::from(ruler.left)).max(0);
            let line = if places[at] > i32::from(ruler.right) { (past / wide).min(lines - 1) } else { 0 };
            let down = self.out.top + line * height + place::above_icon(height);
            let down = down.clamp(0, i16::MAX.into()) as i16;
            let across = (places[at] - line * wide).clamp(i16::MIN.into(), i16::MAX.into()) as i16;
            let found = Some(Place { down, across });
            let Icons { page, date, time } = &mut self.out.icons;
            *[page, date, time][icon] = found;
        }
        let mut from = 0;
        let mut left = lines;
        loop {
            // One text of the file is not as long as a paragraph can be here.
            let mut to = text.len().min(from + MOST_TEXT);
            let first = looks.partition_point(|look| look.0 <= from).saturating_sub(1);
            if let Some(look) = looks.get(first + MOST_LOOKS) {
                to = to.min(look.0);
            }
            let is_last = to == text.len();
            let mut content = text[from..to].to_vec();
            content.extend(is_last.then_some(b'\r'));
            let holds = looks[first..].iter().take_while(|look| look.0 < to || is_last);
            let looks =
                holds.map(|&(at, look)| Look { from: at.saturating_sub(from) as u16, ..look }).collect();
            // At most as many lines in all as it has.
            let count =
                if is_last { left } else { (left * (to - from) as i32 / (text.len() - from) as i32).max(1) };
            left = (left - count).max(1);
            let heights = heights(height, count);
            self.item(
                height * count,
                Content::Text(Text { text: content, looks, alignment, lines: heights }),
            );
            if is_last {
                break;
            }
            from = to;
        }
    }

    // The text.

    fn main(&mut self, header: i32, footer: i32) -> Result<Window<'static>, Error> {
        let document = self.document;
        let page = &self.page;
        let edges = [
            if header > 0 { page.header } else { page.margins.top },
            if footer > 0 { page.footer } else { page.margins.bottom },
        ];
        let reached = (page.height - edges[0] - edges[1]).in_units(Unit::POINT).clamp(72, 30_000) as i32;
        self.start(header.min(reached / 2), reached - footer.min(reached / 2));
        for (number, section) in document.sections.iter().enumerate() {
            self.page = section.page;
            if number > 0 {
                match section.start {
                    SectionStart::Page => self.out.new_page = true,
                    SectionStart::EvenPage | SectionStart::OddPage => {
                        self.out.new_page = true;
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
        Ok(self.finish())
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
        if props.page_break_before == Some(true) && !self.out.items.is_empty() {
            if self.in_band {
                self.lose(What::ParagraphFormat, How::Dropped);
            } else {
                self.out.new_page = true;
            }
        }
        let mut pieces = Vec::new();
        self.inlines(p.typed_label(), p.style, &mut pieces)?;
        self.inlines(&p.inlines, p.style, &mut pieces)?;
        let mark = self.look(&p.mark, None, p.style, false);
        let tabs = pieces.iter().map(|piece| match piece {
            Piece::Text(text, _) => text.iter().filter(|&&b| b == b'\t').count(),
            _ => 0,
        });
        let mut ruler = self.ruler_of(&props, tabs.sum());
        let mut sizes: Vec<u8> = pieces.iter().filter_map(Piece::size).collect();
        sizes.push(mark.size);
        self.spacing(
            &mut ruler,
            props.line_spacing.unwrap_or_default(),
            sizes.into_iter().max().unwrap_or(12),
        );
        self.pieces(pieces, ruler, mark)?;
        self.paragraph += 1;
        Ok(())
    }

    /// Writes the pieces of a paragraph: its text, parted where a picture or a page break is.
    fn pieces(&mut self, pieces: Vec<Piece>, mut ruler: Ruler, mark: Look) -> Result<(), Error> {
        let is_text = |piece: &Piece| matches!(piece, Piece::Text(..) | Piece::Icon(..));
        if pieces.len() > 1 && !pieces.iter().all(is_text) {
            self.lose(What::ParagraphFormat, How::Approximated);
        }
        let mut line = Line::default();
        let mut needs_text = true;
        for piece in pieces {
            match piece {
                Piece::Text(more, look) => {
                    self.budget.memory(8 * more.len())?;
                    self.budget.work(16 * more.len())?;
                    line.look(look);
                    line.text.extend(more);
                    needs_text = true;
                }
                Piece::Icon(icon, look) => {
                    line.look(look);
                    line.icons.push((icon, line.text.len()));
                    // MacWrite prints an icon over the text.
                    line.text.extend(std::iter::repeat_n(ROOM, place::room(icon)));
                    needs_text = true;
                }
                Piece::Picture { width, height, data } => {
                    if !line.text.is_empty() {
                        self.line(std::mem::take(&mut line), None, &ruler);
                    }
                    self.before(&ruler, false);
                    let left = starts(&ruler, ruler.alignment, width);
                    let clamp = |n: i32| n.clamp(i16::MIN.into(), i16::MAX.into()) as i16;
                    let frame = [0, clamp(left), clamp(height), clamp(left + width)];
                    self.budget.memory(2 * data.len())?;
                    let data = Cow::Owned(data.to_vec());
                    self.item(height, Content::Picture(Picture { frame, data }));
                    needs_text = false;
                }
                Piece::Line | Piece::Page => {
                    let is_line = matches!(piece, Piece::Line);
                    if is_line || !line.text.is_empty() || self.out.items.is_empty() {
                        let after = line.looks.last().map_or(mark, |last| last.1);
                        self.line(std::mem::take(&mut line), Some(after), &ruler);
                    }
                    self.out.new_page |= !is_line;
                    ruler.first = ruler.left;
                    needs_text = true;
                }
            }
        }
        if needs_text {
            self.line(line, Some(mark), &ruler);
        }
        self.budget.memory(4 * size_of::<Item<'_>>())
    }

    /// Writes a line of text, whose end looks like this.
    fn line(&mut self, mut line: Line, mark: Option<Look>, ruler: &Ruler) {
        if let Some(mark) = mark {
            line.look(mark);
        }
        self.text_item(&line, ruler);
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
                    self.budget.work(text.len())?;
                    self.text(text, look, out);
                }
                // In a row of a table the tabs are between the cells.
                InlineKind::Tab => add(out, if self.in_cell { b" " } else { b"\t" }.to_vec(), look),
                InlineKind::LineBreak if self.in_cell => add(out, b" ".to_vec(), look),
                InlineKind::LineBreak => out.push(Piece::Line),
                InlineKind::Break(Break::Page) if !self.in_cell && !self.in_band => out.push(Piece::Page),
                InlineKind::Break(_) => self.lose(What::Section, How::Dropped),
                InlineKind::Note(id) => self.note(*id, look, out),
                InlineKind::NoteNumber => {
                    if let Some(number) = self.note_number {
                        add(out, number.to_string().into_bytes(), look);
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
        let notes = if is_end && !self.in_band { &mut self.end_notes } else { &mut self.notes };
        notes.push((id, number));
        add(out, number.to_string().into_bytes(), look);
    }

    fn field(
        &mut self,
        field: &'a Field,
        look: Look,
        paragraph: Option<StyleId>,
        out: &mut Vec<Piece>,
    ) -> Result<(), Error> {
        let icon = match field.kind {
            _ if field.kind.is_page_number() => Some(0),
            FieldKind::Date => Some(1),
            FieldKind::Time => Some(2),
            _ => None,
        };
        if let Some(icon) = icon.filter(|_| self.in_band) {
            // A window has each of them once.
            let Icons { page, date, time } = &self.out.icons;
            let is_new = [page, date, time][icon].is_none()
                && !out.iter().any(|piece| matches!(piece, Piece::Icon(other, _) if *other == icon));
            if is_new {
                if matches!(field.kind, FieldKind::Word(_)) {
                    self.lose(What::Field, How::Approximated);
                }
                out.push(Piece::Icon(icon, look));
            } else {
                self.lose(What::Field, How::Dropped);
            }
            return Ok(());
        }
        self.lose(What::Field, if field.result.is_empty() { How::Dropped } else { How::Replaced });
        self.inlines(&field.result, paragraph, out)
    }

    fn picture(&mut self, placed: &PlacedPicture, out: &mut Vec<Piece>) {
        let picture = self.document.pictures.get(placed.picture.0 as usize);
        // MacWrite has QuickDraw's pictures only, and an item has 65,535 bytes at most.
        let fits = |picture: &&docmeleon_text::Picture| {
            picture.kind == PictureKind::Pict && (10..=65_527).contains(&picture.data.len())
        };
        let Some(picture) = picture.filter(fits) else {
            self.lose(What::Picture, How::Dropped);
            return;
        };
        // Without a size it is as large as it says itself.
        let word = |at: usize| i32::from(i16::from_be_bytes([picture.data[at], picture.data[at + 1]]));
        let points = |length: Length| length.in_units(Unit::POINT).clamp(1, 30_000) as i32;
        let width = placed.width.map_or(word(8) - word(4), points).clamp(1, 30_000);
        let height = placed.height.map_or(word(6) - word(2), points).clamp(1, 30_000);
        if placed.crop != Sides::default() {
            self.lose(What::Picture, How::Approximated);
        }
        out.push(Piece::Picture { width, height, data: picture.data.clone() });
    }
}

impl Piece {
    fn look(&self) -> Option<Look> {
        match self {
            Piece::Text(_, look) | Piece::Icon(_, look) => Some(*look),
            _ => None,
        }
    }

    fn size(&self) -> Option<u8> {
        self.look().map(|look| look.size)
    }
}

/// Adds text to the pieces, to the last one if it looks the same.
fn add(out: &mut Vec<Piece>, letters: Vec<u8>, look: Look) {
    match out.last_mut() {
        Some(Piece::Text(text, last)) if *last == look => text.extend(letters),
        _ if letters.is_empty() => {}
        _ => out.push(Piece::Text(letters, look)),
    }
}

fn first_look() -> Look {
    Look { size: 12, font: fonts::GENEVA, ..Look::default() }
}

/// So many lines of one height, as a file has them.
fn heights(height: i32, count: i32) -> Vec<u8> {
    let mut out = Vec::new();
    let mut left = count;
    while left > 0 {
        let here = left.min(127);
        out.push(height as u8);
        out.extend((here > 1).then_some(0x80 | here as u8));
        left -= here;
    }
    out
}
