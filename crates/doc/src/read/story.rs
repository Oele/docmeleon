//! The walk through a part of the text: the main one, a header, a footer, a note or a text box, with the tables and fields in it.

use std::ops::Range;
use std::rc::Rc;

use docmeleon_core::{Error, How, Length, What};
use docmeleon_text::{Block, Break, Field, FieldKind, Inline, InlineKind, Note, NoteId, Row, Symbol, Table};
use docmeleon_word::read::chars::Script;
use docmeleon_word::read::inlines::{begin_with_mark, first_of, last_inlines, put};
use docmeleon_word::read::signs::has_signs;
use docmeleon_word::read::styles::Look;
use docmeleon_word::read::tables::{join_across, turn};

use super::Reader;
use super::lists::Counts;
use super::paragraphs::{Build, Run, nesting};
use super::properties::with_long_ones;
use super::tables::{self, Planned, RawRow};
use super::text::{CELL, ParaAt, west};
use crate::bytes::{long, part, word};
use crate::fib::{Part, WORD_2002};
use crate::names::{name_of_field, number_of_field};
use crate::old::early::mac::sign as sign_of_mac;

/// A mark of a note that is not its number has at most so many letters.
const LONGEST_MARK: u32 = 20;
/// What says that it is deeper in tables than this is damaged.
const DEEPEST: u32 = 10_000;

/// A text that paragraphs come after each other in: all of it, or a cell.
#[derive(Debug, Default)]
pub(super) struct Story {
    pub(super) blocks: Vec<Block>,
    /// The paragraph that is being read.
    pub(super) build: Option<Build>,
    /// What stood in paragraphs whose mark is gone, for the next one.
    pub(super) carried: Vec<Inline>,
    /// Ends of places with names between paragraphs.
    pub(super) marks: Vec<Inline>,
    /// The text boxes that hang on the paragraph.
    pub(super) boxes: Vec<Block>,
    pub(super) fields: Vec<Frame>,
    table: Option<OpenTable>,
    /// What a table says of the text.
    pub(super) look: Rc<Look>,
}

/// A table whose end has not come.
#[derive(Debug, Default)]
struct OpenTable {
    planned: std::vec::IntoIter<Planned>,
    rows: Vec<Row>,
    row: Planned,
    /// The cells of the row that have ended.
    cells: Vec<Vec<Block>>,
}

/// A field whose end has not come.
#[derive(Debug, Default)]
pub(super) struct Frame {
    instruction: String,
    /// What follows is its result.
    pub(super) shows: bool,
    pub(super) result: Vec<Inline>,
    /// It goes on beyond a paragraph.
    is_spread: bool,
    /// Which one it is, by its number in the file.
    number: Option<u8>,
    /// Its end does not come, so that it goes no further than this paragraph.
    is_open: bool,
    /// Whether the box of a form is checked.
    is_checked: Option<bool>,
}

impl Frame {
    /// Word's own word for the field, where the program spoke another language.
    fn translate(&mut self) {
        let own = self.instruction.trim_start();
        let rest = own.trim_start_matches(|c: char| !c.is_whitespace() && c != '\\' && c != '"');
        let has_word = rest.len() < own.len() && number_of_field(own).is_none();
        if let Some(name) = self.number.and_then(name_of_field).filter(|_| has_word && !self.shows) {
            self.instruction = format!("{name}{rest}");
        }
    }

    /// What it shows; none if there is no such thing.
    fn kind(&self) -> Option<FieldKind> {
        let instruction = self.instruction.trim();
        (!instruction.is_empty()).then(|| FieldKind::of_word(instruction))
    }

    /// Whether it is an object of another program, of which only the picture is read. It may be in a file of its own.
    fn is_object(&self) -> bool {
        let name = self.instruction.split_whitespace().next().unwrap_or_default();
        let has_picture = || self.result.iter().any(|inline| matches!(inline.kind, InlineKind::Picture(_)));
        name.eq_ignore_ascii_case("EMBED") || name.eq_ignore_ascii_case("LINK") && has_picture()
    }
}

/// Where the walk is, in one text.
#[derive(Debug, Default)]
pub(super) struct At {
    /// All of the text, and the cells that it is in now.
    stories: Vec<Story>,
    pub(super) run: Run,
    pub(super) counts: Counts,
    /// Where fields start that do not end.
    open_fields: Vec<u32>,
}

impl At {
    /// The column that the open cell is in; none outside of tables.
    pub(super) fn column(&self) -> Option<usize> {
        let around = self.stories.len().checked_sub(2)?;
        Some(self.stories[around].table.as_ref()?.cells.len())
    }
}

/// A paragraph with how deep it is in tables, and whether it ends a cell or a row there.
struct Nested {
    para: ParaAt,
    depth: u32,
    ends_cell: bool,
    ends_row: bool,
}

impl Reader<'_> {
    /// Reads a stretch of the text.
    pub(super) fn story(&mut self, chars: Range<u32>, part: Part) -> Result<Vec<Block>, Error> {
        let open_fields = self.text.fields_without_end(&chars, &mut self.budget)?;
        let at = At { stories: vec![Story::default()], open_fields, ..At::default() };
        let around = std::mem::replace(&mut self.at, at);
        if part == Part::Main {
            // Lists are counted through all sections.
            self.at.counts = std::mem::take(&mut self.main_counts);
        }
        let mut paras: Vec<Nested> = Vec::new();
        for para in self.text.paragraphs(self.records, chars, &mut self.budget)? {
            self.budget.memory(size_of::<Nested>())?;
            self.budget.work(1 + para.said(self.records).len())?;
            let (mut depth, ends_cell, mut ends_row) = nesting(self.records, &para);
            if depth > DEEPEST {
                (depth, ends_row) = (1, ends_row && para.mark == CELL);
            }
            if para.mark == CELL {
                depth = depth.max(1);
            }
            let ends_cell = if depth <= 1 { para.mark == CELL } else { ends_cell || para.mark == CELL };
            let (ends_cell, ends_row) = (ends_cell && !ends_row, ends_row && depth > 0);
            paras.push(Nested { para, depth, ends_cell, ends_row });
        }
        for at in 0..paras.len() {
            let Nested { para, depth, ends_cell, ends_row } = &paras[at];
            let depth = *depth as usize;
            self.budget.depth(depth)?;
            while self.at.stories.len() > depth + 1 {
                self.close_table()?;
            }
            while self.at.stories.len() < depth + 1 {
                self.open_table(&paras[at..])?;
            }
            if *ends_row {
                self.end_row(para)?;
                continue;
            }
            self.begin_paragraph(Some(para))?;
            self.inlines(para, part)?;
            self.end_paragraph();
            if *ends_cell {
                self.end_cell()?;
            }
        }
        while self.at.stories.len() > 1 {
            self.close_table()?;
        }
        let blocks = self.end_story()?;
        if part == Part::Main {
            self.main_counts = std::mem::take(&mut self.at.counts);
        }
        self.at = around;
        Ok(blocks)
    }

    /// The text that is being read.
    pub(super) fn current(&mut self) -> &mut Story {
        if self.at.stories.is_empty() {
            self.at.stories.push(Story::default());
        }
        let last = self.at.stories.len() - 1;
        &mut self.at.stories[last]
    }

    /// Ends a text or a cell, and gives what is in it.
    fn end_story(&mut self) -> Result<Vec<Block>, Error> {
        if !self.current().carried.is_empty() || !self.current().boxes.is_empty() {
            self.begin_paragraph(None)?;
            self.end_paragraph();
        }
        // The text in the instruction of a field without an end shows nowhere.
        if self.current().fields.iter().any(|field| !field.shows && !field.instruction.trim().is_empty()) {
            self.lose(What::Field, How::Dropped);
        }
        let mut story = self.at.stories.pop().unwrap_or_default();
        let mut marks = std::mem::take(&mut story.marks);
        if let Some(last) = last_inlines(&mut story.blocks) {
            last.append(&mut marks);
        }
        Ok(story.blocks)
    }

    // Tables.

    /// Begins a table in the current text, with the first paragraph of `paras`, and looks ahead to all its rows.
    fn open_table(&mut self, paras: &[Nested]) -> Result<(), Error> {
        let level = self.at.stories.len() as u32;
        let is_old = self.records.fib.version < WORD_2002;
        let mut rows = Vec::new();
        let mut count = 0;
        for nested in paras {
            self.budget.work(1)?;
            if nested.depth < level {
                break;
            }
            if nested.depth > level {
                continue;
            }
            if nested.ends_row {
                let mut said = with_long_ones(self.records, nested.para.said(self.records));
                said.push(nested.para.of_piece(self.records).long);
                self.budget.work(said.iter().map(|said| said.len()).sum())?;
                self.budget.memory(size_of::<RawRow>() + count * 256)?;
                rows.push(RawRow::read(&said, count, is_old, &mut self.lost));
                count = 0;
            } else if nested.ends_cell {
                count += 1;
            }
        }
        let planned = tables::plan(rows, &mut self.sheet.tables, &mut self.lost, &mut self.budget)?;
        self.tell();
        self.budget.memory(size_of::<Story>())?;
        let table = OpenTable { planned: planned.into_iter(), ..OpenTable::default() };
        // Text that is waiting for a paragraph stands before the table.
        if !self.current().carried.is_empty() {
            self.begin_paragraph(None)?;
            self.end_paragraph();
        }
        self.current().table = Some(table);
        self.next_row();
        self.begin_cell();
        Ok(())
    }

    fn next_row(&mut self) {
        if let Some(table) = &mut self.current().table {
            (table.row, table.cells) = (table.planned.next().unwrap_or_default(), Vec::new());
        }
    }

    fn begin_cell(&mut self) {
        let table = self.current().table.as_ref();
        let look = table.and_then(|table| table.row.looks.get(table.cells.len())).cloned();
        self.at.stories.push(Story { look: look.unwrap_or_default(), ..Story::default() });
    }

    fn end_cell(&mut self) -> Result<(), Error> {
        let blocks = self.end_story()?;
        if let Some(table) = &mut self.current().table {
            table.cells.push(blocks);
        }
        self.begin_cell();
        Ok(())
    }

    /// Ends a row at its mark.
    fn end_row(&mut self, para: &ParaAt) -> Result<(), Error> {
        // What stands behind the last cell belongs to no cell.
        let rest = self.end_story()?;
        self.keep_places(para)?;
        let is_gone = self.is_gone(para);
        if is_gone {
            self.lose(What::Revision, How::Dropped);
        }
        if let Some(table) = &mut self.current().table {
            let Planned { mut row, goes_across, is_backward, .. } = std::mem::take(&mut table.row);
            let mut cells = std::mem::take(&mut table.cells);
            if let Some(last) = cells.last_mut() {
                last.extend(rest);
            }
            for (cell, blocks) in row.cells.iter_mut().zip(cells) {
                cell.blocks = blocks;
            }
            join_across(&mut row, &goes_across);
            if is_backward {
                turn(&mut row);
            }
            if !row.cells.is_empty() && !is_gone {
                table.rows.push(row);
            }
        }
        self.next_row();
        self.begin_cell();
        Ok(())
    }

    /// Ends the innermost table. Cells of a row that has no end stand in the text.
    fn close_table(&mut self) -> Result<(), Error> {
        let rest = self.end_story()?;
        let story = self.current();
        let Some(table) = story.table.take() else { return Ok(()) };
        if !table.rows.is_empty() {
            story.blocks.push(Block::Table(Table { rows: table.rows }));
        }
        let is_broken = !table.cells.is_empty() || !rest.is_empty();
        story.blocks.extend(table.cells.into_iter().flatten().chain(rest));
        if is_broken {
            self.lose(What::Table, How::Dropped);
        }
        Ok(())
    }

    /// Whether a tracked change took the mark of a paragraph out.
    fn is_gone(&self, para: &ParaAt) -> bool {
        let at = para.chars.end;
        let stretch = self.text.stretch(self.text.stretch_at(at)).filter(|s| s.chars.contains(&at));
        stretch.is_some_and(|stretch| {
            let gone = stretch.prls(self.records).filter(|prl| prl.code == 0x0800).last();
            gone.is_some_and(|prl| prl.byte() != 0)
        })
    }

    /// Lets places with names that start or end at the end of a row do so after it.
    fn keep_places(&mut self, para: &ParaAt) -> Result<(), Error> {
        while let Some((&at, _)) = self.places.range(para.chars.start..=para.chars.end).next() {
            for mark in self.places.remove(&at).unwrap_or_default() {
                self.mark(mark)?;
            }
        }
        Ok(())
    }

    // What is in a paragraph.

    fn inlines(&mut self, para: &ParaAt, part: Part) -> Result<(), Error> {
        let end = para.chars.end;
        let mut at = para.chars.start;
        let mut place = self.text.stretch_at(at);
        let mut units: Vec<u16> = Vec::new();
        while at < end {
            let Some(stretch) = self.text.stretch(place).filter(|s| s.chars.start < end).cloned() else {
                break;
            };
            place += 1;
            at = at.max(stretch.chars.start);
            let to = stretch.chars.end.min(end);
            self.set_run(&stretch)?;
            self.budget.work((to - at) as usize)?;
            while at < to {
                // Up to where a place with a name starts or ends, or a note with a mark of its own hangs.
                let next = self.places.range(at..to).next().map_or(to, |(&at, _)| at);
                let note = self.marked.range(at..to).next().copied();
                let stop = next.min(note.unwrap_or(to));
                if !self.at.run.marks.is_gone {
                    for at in at..stop {
                        self.unit(stretch.unit(self.records, at), at, &mut units, part)?;
                    }
                }
                self.put_units(&mut units)?;
                at = stop;
                if next == at && at < to {
                    for mark in self.places.remove(&at).unwrap_or_default() {
                        self.mark(mark)?;
                    }
                }
                if note == Some(at) {
                    self.marked.remove(&at);
                    // How long a mark is no file says: it ends where the looks change, a space stands or the next one starts.
                    let next = self.marked.range(at..to).next().copied().unwrap_or(to);
                    let until = next.min(at + LONGEST_MARK);
                    let mut mark: Vec<u16> = (at..until).map(|at| stretch.unit(self.records, at)).collect();
                    let is_space = |unit: &u16| matches!(unit, 0x09 | 0x20 | 0xa0);
                    let before = mark.iter().take_while(|unit| is_space(unit)).count();
                    mark.truncate(before + mark[before..].iter().take_while(|unit| !is_space(unit)).count());
                    let until = at + mark.len() as u32;
                    let mark = String::from_utf16_lossy(&mark);
                    let mark = mark.trim_matches(|c: char| c.is_control());
                    if !self.at.run.marks.is_gone {
                        self.note(at, Some(mark))?;
                    }
                    at = until;
                }
            }
        }
        // Those at the mark of the paragraph itself.
        while let Some((&at, _)) = self.places.range(para.chars.start..=end).next() {
            for mark in self.places.remove(&at).unwrap_or_default() {
                self.mark(mark)?;
            }
        }
        Ok(())
    }

    fn put_units(&mut self, units: &mut Vec<u16>) -> Result<(), Error> {
        if units.is_empty() {
            return Ok(());
        }
        let text: String = char::decode_utf16(units.drain(..))
            .map(|c| c.unwrap_or(char::REPLACEMENT_CHARACTER))
            .filter(|c| !c.is_control())
            .collect();
        if let Some(field) = self.current().fields.last_mut().filter(|field| !field.shows) {
            field.instruction.push_str(&text);
            return self.budget.memory(text.len());
        }
        self.put_text(&text)
    }

    /// Takes one character: a letter, or something that stands for something else.
    fn unit(&mut self, unit: u16, at: u32, units: &mut Vec<u16>, part: Part) -> Result<(), Error> {
        let is_special = self.at.run.marks.is_special;
        if is_special
            && self.records.fib.is_of_mac()
            && let Some(sign) = sign_of_mac(unit)
        {
            self.put_units(units)?;
            return self.sign_of_mac(sign);
        }
        let plain = match unit {
            0x28 if is_special && self.at.run.marks.sign.is_some() => None,
            0x1e => Some(0x2011),
            0x1f => Some(0xad),
            0x20.. => Some(unit),
            _ => None,
        };
        if let Some(plain) = plain {
            units.push(plain);
            return Ok(());
        }
        self.put_units(units)?;
        match unit {
            0x13 => return self.begin_field(at),
            0x14 => {
                if let Some(field) = self.current().fields.last_mut() {
                    field.translate();
                    field.shows = true;
                }
                return Ok(());
            }
            0x15 => return self.end_field(),
            _ => {}
        }
        if self.current().fields.last().is_some_and(|field| !field.shows) {
            // In an instruction stands what a form says of itself.
            if unit == 1 && self.at.run.marks.is_data {
                let is_checked = self.at.run.marks.picture.and_then(|at| self.is_checked(at as usize));
                if let Some(field) = self.current().fields.last_mut() {
                    field.is_checked = is_checked.or(field.is_checked);
                }
            }
            return Ok(());
        }
        match unit {
            0x09 => self.put(InlineKind::Tab),
            0x0b => self.put(InlineKind::LineBreak),
            0x0c => self.put(InlineKind::Break(Break::Page)),
            0x0e => self.put(InlineKind::Break(Break::Column)),
            0x28 => {
                let Some((font, code)) = self.at.run.marks.sign else { return Ok(()) };
                let font = (self.fonts.name(font), self.fonts.has_signs(font));
                self.put_sign(code.into(), Some(font), None)
            }
            // Word 5 for the Macintosh and before it have it at the begin of a formula in the text, which stays as it is.
            0x06 if self.records.fib.is_of_mac() => {
                self.lose(What::Field, How::Replaced);
                Ok(())
            }
            _ if !is_special => Ok(()),
            0x01 => self.picture(),
            0x02 if matches!(part, Part::Footnotes | Part::Endnotes) => self.put(InlineKind::NoteNumber),
            0x02 => self.note(at, None),
            0x05 => {
                self.lose(What::Comment, How::Dropped);
                Ok(())
            }
            0x08 => self.drawing(at),
            _ => Ok(()),
        }
    }

    /// A sign that stands for something else in Word for the Macintosh.
    fn sign_of_mac(&mut self, sign: u8) -> Result<(), Error> {
        let kind = match sign {
            2 => FieldKind::PageNumber,
            3 => FieldKind::Date,
            4 => FieldKind::Time,
            0x1d => FieldKind::of_word("DATE \\@ \"MMM d, yyyy\""),
            _ => {
                self.lose(What::Field, How::Dropped);
                return Ok(());
            }
        };
        self.put(InlineKind::Field(Field { kind, result: Vec::new() }))
    }

    fn picture(&mut self) -> Result<(), Error> {
        let marks = &self.at.run.marks;
        let is_old = self.records.fib.is_old();
        let at = marks.picture.filter(|_| !marks.is_data && (!marks.is_object || is_old));
        let Some(at) = at else {
            self.lose(What::Object, How::Dropped);
            return Ok(());
        };
        let pictures = &mut self.document.pictures;
        let placed = if marks.is_object {
            // The number of the object, which has the picture itself.
            Some(self.pictures.of_object(self.records, at, pictures, &mut self.budget)?)
        } else {
            self.pictures.in_line(self.records, at as usize, pictures, &mut self.budget)?
        };
        match placed {
            Some(placed) if placed.picture.is_some() => {
                if placed.is_turned {
                    self.lose(What::Picture, How::Approximated);
                }
                match placed.picture {
                    Some(picture) => self.put(InlineKind::Picture(picture)),
                    None => Ok(()),
                }
            }
            Some(placed) if !placed.has_picture => {
                self.lose(What::Object, How::Dropped);
                Ok(())
            }
            _ => {
                self.lose(What::Picture, How::Dropped);
                Ok(())
            }
        }
    }

    /// A drawing that text flows around: its pictures stand in the text, and the texts of its boxes behind the paragraph.
    fn drawing(&mut self, at: u32) -> Result<(), Error> {
        let Some(shape) = self.shapes.get(&at).copied() else {
            self.lose(What::Object, How::Dropped);
            return Ok(());
        };
        let size = shape.size.map(|side| Length::twips(side.max(0)));
        let pictures = &mut self.document.pictures;
        let all = self.pictures.drawing(self.records, shape.id, size, pictures, &mut self.budget)?;
        let mut has_any = false;
        for placed in all {
            if let Some(picture) = placed.picture {
                has_any = true;
                self.lose(What::Picture, How::Approximated);
                self.put(InlineKind::Picture(picture))?;
            } else if placed.has_picture {
                has_any = true;
                self.lose(What::Picture, How::Dropped);
            }
            has_any |= self.text_box(placed.id)?;
        }
        // One whose shape is not in the file may have a text all the same.
        has_any |= self.text_box(shape.id)?;
        if !has_any {
            self.lose(What::Object, How::Dropped);
        }
        Ok(())
    }

    fn text_box(&mut self, id: u32) -> Result<bool, Error> {
        let Some(chars) = self.boxes.remove(&id) else { return Ok(false) };
        let mut blocks = self.story(chars, Part::Boxes)?;
        self.lose(What::Object, How::Approximated);
        self.current().boxes.append(&mut blocks);
        Ok(true)
    }

    fn note(&mut self, at: u32, mark: Option<&str>) -> Result<(), Error> {
        let Some(note) = self.notes.remove(&at) else {
            self.lose(What::Note, How::Dropped);
            return Ok(());
        };
        self.budget.memory(size_of::<Note>() + 32)?;
        let id = NoteId(self.document.notes.len() as u32);
        let mark = mark.filter(|_| !note.has_number).map(Into::into);
        self.document.notes.push(Note { kind: note.kind, mark, blocks: Vec::new() });
        self.put(InlineKind::Note(id))?;
        let blocks = self.story(note.chars, Part::Footnotes)?;
        let note = &mut self.document.notes[id.0 as usize];
        note.blocks = blocks;
        begin_with_mark(note);
        Ok(())
    }

    /// Puts something in the paragraph, or in the field that is open in it.
    pub(super) fn put_inline(&mut self, inline: Inline) -> Result<(), Error> {
        let story = self.current();
        let target = match (story.fields.last_mut(), &mut story.build) {
            (Some(field), _) => &mut field.result,
            (None, Some(build)) => &mut build.paragraph.inlines,
            (None, None) => return Ok(()),
        };
        let size = put(inline, target);
        self.budget.memory(size)
    }

    // Fields.

    fn begin_field(&mut self, at: u32) -> Result<(), Error> {
        let is_open = self.at.open_fields.binary_search(&at).is_ok();
        self.budget.memory(size_of::<Frame>())?;
        let depth = self.current().fields.len();
        self.budget.depth(depth)?;
        let number = self.fields.get(&at).copied();
        self.current().fields.push(Frame { is_open, number, ..Frame::default() });
        Ok(())
    }

    fn end_field(&mut self) -> Result<(), Error> {
        let Some(mut field) = self.current().fields.pop() else { return Ok(()) };
        field.translate();
        if let Some(above) = self.current().fields.last_mut().filter(|above| !above.shows) {
            // One in the instruction of another says what stands there.
            for inline in &field.result {
                if let InlineKind::Text(text) = &inline.kind {
                    above.instruction.push_str(text);
                }
            }
            return Ok(());
        }
        let kind = field.kind();
        let is_link = matches!(&kind, Some(FieldKind::Link(to)) if !to.is_empty());
        if let Some(symbol) = Symbol::of(&field.instruction) {
            let Symbol { code, is_unicode, font, size } = symbol;
            // The codes below 256 are those of Windows in the West, or of the font.
            let c = u8::try_from(code).ok().filter(|_| !is_unicode && font.is_none());
            let code = c.map_or(code, |byte| u32::from(west(byte)));
            let font = font.map(|name| (Some(name.as_str().into()), has_signs(&name)));
            return self.put_sign(code, font, size);
        }
        let is_object = field.is_object();
        let result = std::mem::take(&mut field.result);
        if is_object {
            self.lose(What::Object, How::Approximated);
            return result.into_iter().try_for_each(|inline| self.put_inline(inline));
        }
        match kind {
            Some(_) if is_link && result.is_empty() => Ok(()),
            Some(kind) if is_link || !field.is_spread && !matches!(kind, FieldKind::Link(_)) => {
                let (style, props) = match first_of(&result) {
                    Some(first) => (first.style, first.props.clone()),
                    None => (self.at.run.style, self.looks(Script::West)?),
                };
                let mut result = result;
                if let Some(is_checked) = field.is_checked.filter(|_| result.is_empty()) {
                    let sign = if is_checked { "☒" } else { "☐" };
                    result.push(Inline { style, props: props.clone(), ..Inline::text(sign) });
                }
                let kind = InlineKind::Field(Field { kind, result });
                self.put_inline(Inline { style, props, ..Inline::new(kind) })
            }
            kind => {
                // Its result stands in the text without it.
                if kind.is_some_and(|kind| !matches!(kind, FieldKind::Link(_))) {
                    self.lose(What::Field, How::Approximated);
                }
                result.into_iter().try_for_each(|inline| self.put_inline(inline))
            }
        }
    }

    /// Lets what open fields have so far stand in the paragraph that ends. A link is one in each of its paragraphs.
    pub(super) fn break_fields(&mut self) {
        let story = self.current();
        let mut inner: Vec<Inline> = Vec::new();
        for field in story.fields.iter_mut().rev() {
            let mut inlines = std::mem::take(&mut field.result);
            inlines.append(&mut inner);
            field.is_spread |= field.shows || !inlines.is_empty();
            let link = field.kind().filter(|kind| matches!(kind, FieldKind::Link(to) if !to.is_empty()));
            inner = match (link, first_of(&inlines)) {
                (Some(kind), Some(first)) => {
                    let (style, props) = (first.style, first.props.clone());
                    let kind = InlineKind::Field(Field { kind, result: inlines });
                    vec![Inline { style, props, ..Inline::new(kind) }]
                }
                _ => inlines,
            };
        }
        if let Some(build) = &mut story.build {
            build.paragraph.inlines.append(&mut inner);
        }
        // The text in the instruction of a field without an end shows nowhere.
        let hides = |field: &Frame| field.is_open && !field.shows && !field.instruction.trim().is_empty();
        let is_lost = story.fields.iter().any(hides);
        story.fields.retain(|field| !field.is_open);
        if is_lost {
            self.lose(What::Field, How::Dropped);
        }
    }

    /// Whether the box of a form is checked, by what stands in the stream with the data; none if it is no box.
    fn is_checked(&self, at: usize) -> Option<bool> {
        const CHECKBOX: u16 = 1;
        let is_old = self.records.fib.is_old();
        let data = if is_old { &self.records.main } else { &self.records.data };
        let own = part(data, at, long(data, at)? as usize);
        let form = own.get(usize::from(word(own, 4)?)..)?;
        if is_old {
            // Without the mark at the start, and with a name of one byte for each letter.
            let bits = word(form, 0).filter(|bits| bits & 3 == CHECKBOX)?;
            let usual = || Some(word(form, 10 + usize::from(*form.get(8)?))? != 0);
            return if bits >> 2 & 31 == 25 { usual() } else { Some(bits >> 2 & 31 != 0) };
        }
        let bits = word(form, 4)?;
        if long(form, 0)? != u32::MAX || bits & 3 != CHECKBOX {
            return None;
        }
        let state = bits >> 2 & 31;
        // One that says nothing is as it was made: behind its name.
        let usual = || Some(word(form, 10 + 2 * usize::from(word(form, 10)?) + 4)? != 0);
        if state == 25 { usual() } else { Some(state != 0) }
    }
}
