//! From a document to a file of WordStar 5.5.
//!
//! That version is the first that has tabs for text in the middle and along the right edge, and the later ones read it. What a
//! paragraph has is said by dot commands before it, if it is another thing than for the one before. Lines are broken here, by
//! about how wide the letters are; a command at the start asks WordStar to do that again when it prints.

mod bands;
mod layout;
mod looks;

use std::borrow::Cow;

use docmeleon_core::{Budget, Color, Error, How, Length, Limits, Losses, Place as Where, Rgb, Unit, What};
use docmeleon_text::{
    Alignment, Block, Break, Capitals, CharProps, Document, Feature, FieldKind, Inline, InlineKind,
    LineSpacing, Lines, Note, NoteId, NoteKind, NoteNumbers, NumberKind, NumbersAgain, ParaProps, Paragraph,
    Position, Row, Section, SectionStart, Strike, StyleId, TabKind, TabLeader, TabStop, Table, Underline,
    tell_absent,
};

use crate::codes::put_sequence;
use crate::file::{File, Font, Parts, Version, is_harmless};
use crate::fonts;
use crate::letters::{self, LATIN, Letter, PC, Sets};
use crate::read::{ACROSS, EACH_TAB, HIGH, HUNDREDTH, LEAST, LINE, is_near};
use bands::Sheet;
use looks::Look;

/// So long the text of a note may be: it is in one sequence, whose length is a word, with room for what is around it.
const MOST_NOTE: usize = 60_000;

/// Writes a document as a file of WordStar 5.5, and says what of it is not in the file. Places are in hundredths of an inch, which is
/// not counted as a loss.
pub fn write(document: &Document, limits: &Limits) -> Result<(File<'static>, Losses), Error> {
    let mut budget = Budget::new(limits);
    let full = document.styles_in_full(&mut budget)?;
    let mut writer = Writer {
        document,
        budget,
        losses: Losses::new(),
        full,
        sets: Sets::new(),
        page: PC,
        paragraph: 0,
        depth: 0,
        written_notes: vec![false; document.notes.len()],
        counts: [0; 2],
        note: None,
        in_cell: false,
        later: Vec::new(),
    };
    let has = [Feature::NoteNumbers, Feature::NoteMarks];
    tell_absent(document, &has, &mut writer.losses, &mut writer.budget)?;
    let text = writer.document()?;
    let parts = Parts {
        version: Version::V55,
        driver: Cow::Borrowed(b""),
        text: Cow::Owned(text),
        styles: Vec::new(),
        damaged: 0,
    };
    Ok((File::from_parts(&parts)?, writer.losses))
}

/// Where a text is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Main,
    Note,
    Band,
}

/// Part of a paragraph.
enum Piece {
    Text(Vec<Letter>, Look),
    Tab(Look),
    /// A note's sequence, or in a note that of its number.
    Note(u8, Vec<u8>, Look),
    PageNumber(Look),
    /// What comes after it is on a new line, on a new page, or in a new column.
    Line,
    Break(Break),
}

/// How a paragraph stands, in whole hundredths of an inch.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Lay {
    left: Length,
    right: Length,
    first: Length,
    /// Its own tab stops, or nothing for one at every half inch.
    tabs: Option<Vec<TabStop>>,
    alignment: Alignment,
    /// Every how many lines there is one with text, and how high a line is.
    spacing: u8,
    height: Length,
}

/// A text that is being written, and what holds where it is.
struct Out {
    kind: Kind,
    bytes: Vec<u8>,
    look: Look,
    lay: Lay,
    /// Whether something was said about how lines stand.
    has_alignment: bool,
    underlines_spaces: bool,
    /// Whether there was a font yet that says which set of characters it has.
    has_set: bool,
    sheet: Sheet,
}

struct Writer<'a> {
    document: &'a Document,
    budget: Budget,
    losses: Losses,
    /// What each style comes to, without the document's defaults.
    full: Vec<(CharProps, ParaProps)>,
    sets: Sets,
    /// The set of characters of the document.
    page: u16,
    paragraph: u64,
    depth: usize,
    written_notes: Vec<bool>,
    /// How many footnotes and endnotes there were.
    counts: [u32; 2],
    /// The note that is being written, and its number.
    note: Option<(&'a Note, u32)>,
    in_cell: bool,
    /// Notes that are no notes in the file, and come after the paragraph.
    later: Vec<(NoteId, u32)>,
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

    fn document(&mut self) -> Result<Vec<u8>, Error> {
        let document = self.document;
        self.left_out();
        self.page = self.best_page()?;
        let mut out = Out::new(Kind::Main);
        out.command(".pf on");
        self.note_numbers(&mut out);
        for (number, section) in document.sections.iter().enumerate() {
            let edge = self.section(number, section, &mut out)?;
            self.blocks(&section.blocks, edge, &mut out)?;
        }
        for own in document.own.iter().filter(|own| own.format == crate::NAME && own.key == LINE) {
            self.own_line(&own.data, &mut out)?;
        }
        if self.written_notes.contains(&false) {
            self.lose_all(What::Note, How::Dropped);
        }
        Ok(out.bytes)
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
    }

    /// Says how notes are counted, if it is in another way than from 1.
    fn note_numbers(&mut self, out: &mut Out) {
        let Document { notes, footnotes, endnotes, .. } = self.document;
        for (name, kind, numbers) in
            [(".f#", NoteKind::Footnote, footnotes), (".e#", NoteKind::Endnote, endnotes)]
        {
            let has_some = notes.iter().any(|note| note.kind == kind && note.mark.is_none());
            if !has_some || *numbers == NoteNumbers::default() {
                continue;
            }
            let &NoteNumbers { kind, start, again } = numbers;
            let letter = |first: u8| char::from(first + start.saturating_sub(1) as u8).to_string();
            let start = match kind {
                NumberKind::Decimal if start <= 99_999 => Some(start.to_string()),
                NumberKind::UpperLetter if (1..=26).contains(&start) => Some(letter(b'A')),
                NumberKind::LowerLetter if (1..=26).contains(&start) => Some(letter(b'a')),
                _ => None,
            };
            if start.is_none() || again != NumbersAgain::Never {
                self.lose_all(What::Note, How::Approximated);
            }
            if let Some(start) = start {
                out.command(&format!("{name} {start}"));
            }
        }
    }

    fn blocks(&mut self, blocks: &'a [Block], edge: Length, out: &mut Out) -> Result<(), Error> {
        self.enter()?;
        for block in blocks {
            match block {
                Block::Paragraph(p) => self.paragraph(p, edge, out)?,
                Block::Table(table) => self.table(table, edge, out)?,
            }
            // What the notes of this paragraph name comes after them.
            while !self.later.is_empty() && out.kind == Kind::Main {
                for (id, number) in std::mem::take(&mut self.later) {
                    let note = &self.document.notes[id.0 as usize];
                    let before = self.note.replace((note, number));
                    self.blocks(&note.blocks, edge, out)?;
                    self.note = before;
                }
            }
        }
        self.depth -= 1;
        Ok(())
    }

    /// Writes a line that was kept from another file of WordStar.
    fn own_line(&mut self, line: &[u8], out: &mut Out) -> Result<(), Error> {
        self.budget.memory(line.len())?;
        self.budget.work(line.len())?;
        let is_command = line.starts_with(b".") && line.len() < 0x8000 && is_harmless(line);
        if out.kind == Kind::Main && is_command {
            out.bytes.extend(line);
            out.bytes.extend(b"\r\n");
        } else {
            self.lose(What::Own, How::Dropped);
        }
        Ok(())
    }

    fn paragraph(&mut self, p: &'a Paragraph, edge: Length, out: &mut Out) -> Result<(), Error> {
        self.budget.work(1)?;
        for own in &p.own {
            if own.format == crate::NAME && own.key == LINE {
                self.own_line(&own.data, out)?;
            } else {
                self.lose(What::Own, How::Dropped);
            }
        }
        let props = self.paras(p);
        self.count_paras(&props);
        if props.page_break_before == Some(true) {
            if out.kind == Kind::Main {
                out.command(".pa");
            } else {
                self.lose(What::ParagraphFormat, How::Dropped);
            }
        }
        let mut pieces = Vec::new();
        self.inlines(p.typed_label(), p.style, out.kind, &mut pieces)?;
        self.inlines(&p.inlines, p.style, out.kind, &mut pieces)?;
        let mut mark = self.look(&p.mark, None, p.style, false);
        // After letters only its print controls: the font is that of the last ones.
        if let Some(last) = pieces.iter().rev().find_map(Piece::look) {
            mark = last.with(mark);
        }
        let lay = self.lay(&props, edge, &pieces, out.kind);
        self.pieces(pieces, lay, mark, out)?;
        self.paragraph += 1;
        Ok(())
    }

    fn paras(&self, p: &Paragraph) -> ParaProps {
        let of_style = p.style.and_then(|id| Some(&self.full.get(id.0 as usize)?.1));
        let props = of_style.map_or_else(|| p.props.clone(), |style| p.props.over(style));
        props.over(&self.document.default_paras)
    }

    fn inlines(
        &mut self,
        inlines: &'a [Inline],
        paragraph: Option<StyleId>,
        kind: Kind,
        out: &mut Vec<Piece>,
    ) -> Result<(), Error> {
        self.enter()?;
        for inline in inlines {
            self.budget.work(1)?;
            if !inline.own.is_empty() {
                self.lose(What::Own, How::Dropped);
            }
            let look = self.look(&inline.props, inline.style, paragraph, true);
            match &inline.kind {
                InlineKind::Text(text) => self.text(text, look, out)?,
                // In a row of a table the tabs are between the cells.
                InlineKind::Tab | InlineKind::LineBreak if self.in_cell => self.text(" ", look, out)?,
                InlineKind::Tab => out.push(Piece::Tab(look)),
                InlineKind::LineBreak => {
                    self.lose(What::ParagraphFormat, How::Approximated);
                    out.push(Piece::Line);
                }
                &InlineKind::Break(to) if kind == Kind::Main && !self.in_cell => out.push(Piece::Break(to)),
                InlineKind::Break(_) => self.lose(What::Section, How::Dropped),
                InlineKind::Note(id) => self.note(*id, look, kind, out)?,
                InlineKind::NoteNumber => match self.note {
                    Some((note, number)) if kind == Kind::Note => out.push(self.tag(note, number, look)),
                    Some((_, number)) => self.text(&number.to_string(), look, out)?,
                    None => {}
                },
                InlineKind::Picture(_) => self.lose(What::Picture, How::Dropped),
                InlineKind::Field(field) if kind == Kind::Band && field.kind.is_page_number() => {
                    if field.kind != FieldKind::PageNumber {
                        self.lose(What::Field, How::Approximated);
                    }
                    out.push(Piece::PageNumber(look));
                }
                InlineKind::Field(field) => {
                    self.lose(
                        What::Field,
                        if field.result.is_empty() { How::Dropped } else { How::Replaced },
                    );
                    self.inlines(&field.result, paragraph, kind, out)?;
                }
                InlineKind::Bookmark(_) => {}
                _ => self.lose(What::Unknown, How::Dropped),
            }
            self.budget.memory(size_of::<Piece>())?;
        }
        self.depth -= 1;
        Ok(())
    }

    // Notes.

    fn note(&mut self, id: NoteId, look: Look, kind: Kind, out: &mut Vec<Piece>) -> Result<(), Error> {
        let at = id.0 as usize;
        // A note is written where it is named first, and a header has none.
        let (Some(note), Some(false), true) =
            (self.document.notes.get(at), self.written_notes.get(at), kind != Kind::Band)
        else {
            self.lose(What::Note, How::Dropped);
            return Ok(());
        };
        self.written_notes[at] = true;
        let is_end = note.kind == NoteKind::Endnote;
        let numbers = if is_end { &self.document.endnotes } else { &self.document.footnotes };
        let count = &mut self.counts[usize::from(is_end)];
        let number = numbers.start.saturating_add(*count);
        *count += u32::from(note.mark.is_none());
        self.budget.memory(size_of::<Out>())?;
        if kind == Kind::Main {
            if is_end && note.mark.is_some() {
                // WordStar has one kind of notes with marks, at the bottom of the page.
                self.lose(What::Note, How::Approximated);
            }
            let was = (self.losses.clone(), self.written_notes.clone(), self.counts, self.paragraph);
            self.budget.memory(self.written_notes.len())?;
            self.budget.work(self.written_notes.len())?;
            let before = (self.note.replace((note, number)), std::mem::take(&mut self.in_cell));
            let mut inside = Out::new(Kind::Note);
            self.blocks(&note.blocks, crate::read::RIGHT, &mut inside)?;
            (self.note, self.in_cell) = before;
            let mut text = inside.bytes;
            // The last paragraph ends with the note, but one that is empty has only its return.
            if let Some(rest) = text.strip_suffix(b"\r\n")
                && !rest.ends_with(b"\n")
            {
                text.truncate(rest.len());
            }
            if note.mark.is_some() && !note.blocks.is_empty() && !has_number(&note.blocks) {
                // The mark is only in the sequence for it.
                let Piece::Note(kind, data, _) = self.tag(note, number, look) else { return Ok(()) };
                let mut all = Vec::with_capacity(data.len() + text.len() + 16);
                put_sequence(kind, &data, &mut all);
                all.extend(text);
                text = all;
            }
            if text.len() <= MOST_NOTE {
                out.push(self.note_piece(note, number, &text, look));
                return Ok(());
            }
            (self.losses, self.written_notes, self.counts, self.paragraph) = was;
        }
        // It becomes text.
        self.lose(What::Note, How::Approximated);
        self.later.push((id, number));
        let mark = note.mark.as_deref().map_or_else(|| number.to_string(), str::to_string);
        self.text(&mark, look, out)
    }

    /// The number of a note as WordStar has it, and what kind of number it is.
    fn number_of(note: &Note, number: u32, numbers: &NoteNumbers) -> (u8, u16, u8) {
        let kind = match (note.kind, note.mark.is_some()) {
            (_, true) => 5,
            (NoteKind::Endnote, _) => 4,
            _ => 3,
        };
        let format = match numbers.kind {
            NumberKind::UpperLetter => 0x10,
            NumberKind::LowerLetter => 0x20,
            _ => 0x30,
        };
        (kind, number.min(0x7fff) as u16, if kind == 5 { 0 } else { format })
    }

    fn numbers_of(&self, note: &Note) -> &'a NoteNumbers {
        if note.kind == NoteKind::Endnote { &self.document.endnotes } else { &self.document.footnotes }
    }

    fn note_piece(&mut self, note: &Note, number: u32, text: &[u8], look: Look) -> Piece {
        let (kind, number, format) = Self::number_of(note, number, self.numbers_of(note));
        // The number itself, which needs no word of where the sequence with the number is: from what place that is counted, the
        // description does not say. Only a mark has no other way.
        let mut lines = 1u16;
        let mut own = None;
        for (at, code) in crate::codes(text, Version::V55) {
            match code {
                crate::Code::Return { .. } => lines = lines.saturating_add(1),
                crate::Code::Sequence { kind: other, .. } if other == kind => own = own.or(Some(at)),
                _ => {}
            }
        }
        let tag = match own {
            _ if kind != 5 => number,
            Some(at) => 0x8000 | at as u16,
            None => 0,
        };
        let mut data = Vec::with_capacity(text.len() + 5);
        data.extend(lines.to_le_bytes());
        data.extend(tag.to_le_bytes());
        data.push(format);
        data.extend(text);
        Piece::Note(kind, data, look)
    }

    /// The sequence in a note that shows its number or its mark.
    fn tag(&mut self, note: &Note, number: u32, look: Look) -> Piece {
        let (kind, number, format) = Self::number_of(note, number, self.numbers_of(note));
        let mut data = vec![1, 0];
        data.extend(if kind == 5 { 0 } else { number }.to_le_bytes());
        match &note.mark {
            Some(mark) => {
                for letter in self.letters(mark.chars().take(100)) {
                    put_letter(letter, &mut data);
                }
                data.push(0);
            }
            None => data.push(format),
        }
        Piece::Note(kind, data, look)
    }

    // Tables: each row is a line, with tabs where its cells begin.

    fn table(&mut self, table: &'a Table, edge: Length, out: &mut Out) -> Result<(), Error> {
        self.lose(What::Table, How::Approximated);
        for row in &table.rows {
            self.budget.work(1 + row.cells.len())?;
            let mut pieces = Vec::new();
            let ends = self.row(row, out.kind, &mut pieces)?;
            let wide = ends.last().copied().unwrap_or_default();
            let left = match row.alignment {
                Alignment::Center => (edge - wide).scaled(1, 2),
                Alignment::Right => edge - wide,
                _ => row.left,
            };
            let stop = |&end: &Length| TabStop { position: left + end, ..TabStop::default() };
            let tabs = ends[..ends.len().saturating_sub(1)].iter().map(stop).collect();
            let props = ParaProps { left: Some(left), tabs: Some(tabs), ..ParaProps::default() };
            let mark = pieces.iter().rev().find_map(Piece::look).unwrap_or(out.look);
            let lay = self.lay(&props, edge, &pieces, out.kind);
            self.pieces(pieces, lay, mark, out)?;
            self.paragraph += 1;
        }
        Ok(())
    }

    /// The pieces of a row, and how far from its left edge each of its cells ends.
    fn row(&mut self, row: &'a Row, kind: Kind, out: &mut Vec<Piece>) -> Result<Vec<Length>, Error> {
        let was_in_cell = std::mem::replace(&mut self.in_cell, true);
        let mut ends = Vec::new();
        let mut end = Length::ZERO;
        for (number, cell) in row.cells.iter().enumerate() {
            if number > 0 {
                let look = out.iter().rev().find_map(Piece::look).unwrap_or(Look::first());
                // The cells of a table in a cell are parted by spaces.
                if was_in_cell {
                    self.text(" ", look, out)?;
                } else {
                    out.push(Piece::Tab(look));
                }
            }
            self.enter()?;
            for (number, block) in cell.blocks.iter().enumerate() {
                self.budget.work(1)?;
                if number > 0 {
                    let look = out.iter().rev().find_map(Piece::look).unwrap_or(Look::first());
                    self.text(" ", look, out)?;
                }
                match block {
                    Block::Paragraph(p) => {
                        self.inlines(p.typed_label(), p.style, kind, out)?;
                        self.inlines(&p.inlines, p.style, kind, out)?;
                    }
                    Block::Table(table) => {
                        for row in &table.rows {
                            self.row(row, kind, out)?;
                        }
                    }
                }
            }
            self.depth -= 1;
            end = end + cell.width;
            ends.push(end);
        }
        self.in_cell = was_in_cell;
        Ok(ends)
    }
}

/// Whether a note shows its own number.
fn has_number(blocks: &[Block]) -> bool {
    let is_number = |inline: &Inline| matches!(inline.kind, InlineKind::NoteNumber);
    blocks.iter().any(|block| match block {
        Block::Paragraph(p) => p.typed_label().iter().chain(&p.inlines).any(is_number),
        Block::Table(_) => false,
    })
}

impl Piece {
    fn look(&self) -> Option<Look> {
        match self {
            Piece::Text(_, look) | Piece::Tab(look) | Piece::Note(_, _, look) | Piece::PageNumber(look) => {
                Some(*look)
            }
            Piece::Line | Piece::Break(_) => None,
        }
    }
}

fn put_letter(letter: Letter, out: &mut Vec<u8>) {
    match letter {
        Letter::Plain(byte) => out.push(byte),
        Letter::Extended(byte) => out.extend([0x1b, byte, 0x1c]),
    }
}
