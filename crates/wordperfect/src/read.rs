//! From a WordPerfect file to a document.

mod fonts;
pub(crate) mod pages;
mod state;
mod story;
mod table;

use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;

use docmeleon_core::{Budget, Error, How, Length, Limits, Losses, Place as Where, What};
use docmeleon_packing::wordperfect::{Version, combining, text_of};
use docmeleon_text::*;

use crate::codes::{Code, codes};
use crate::file::{File, Parts};
use crate::packets::before_zero;
use fonts::Fonts;
use pages::{Band, Pages, Start};
use state::{HALF_INCH, State, length};
use story::{Columns as Defined, Edges, Jump, Kind, Open, Room, Story};
use table::{Definition, Frame, TableFrame};

/// Reads the document in a file, and says what of it the document does not have.
pub fn read(file: &File<'_>, limits: &Limits) -> Result<(Document, Losses), Error> {
    let parts = file.parts(limits)?;
    let mut losses = Losses::new();
    for _ in 0..parts.damaged {
        losses.add(What::Damage, How::Dropped, Where::Document);
    }
    let fonts = Fonts::new(&parts, file.version());
    let first = State::new(file.version(), fonts.initial(&parts));
    let mut reader = Reader {
        parts: &parts,
        fonts,
        edges: [0; 2],
        definition: None,
        pictures: HashMap::new(),
        pages: Pages::new(),
        document: Document { default_tab: Some(length(HALF_INCH)), ..Document::default() },
        first,
        losses,
        budget: Budget::new(limits),
        paragraph: 0,
    };
    reader.document()?;
    Ok((reader.document, reader.losses))
}

struct Reader<'p> {
    parts: &'p Parts<'p>,
    fonts: Fonts<'p>,
    /// What holds before the text starts, and where notes and headers start with.
    first: State,
    /// The left and the right margin of most of the text: the right one from the right edge of the paper.
    edges: [i32; 2],
    /// The last table that was defined.
    definition: Option<Rc<Definition>>,
    /// The pictures that are in the document.
    pictures: HashMap<u16, PictureId>,
    pages: Pages,
    document: Document,
    losses: Losses,
    budget: Budget,
    paragraph: u64,
}

fn word(data: &[u8], at: usize) -> Option<u16> {
    data.get(at..at + 2).map(|b| u16::from_le_bytes([b[0], b[1]]))
}

fn number(data: &[u8], at: usize) -> i32 {
    word(data, at).map_or(0, i32::from)
}

impl Reader<'_> {
    fn lose(&mut self, what: What, how: How) {
        self.losses.add(what, how, Where::Paragraph(self.paragraph));
    }

    fn document(&mut self) -> Result<(), Error> {
        let parts = self.parts;
        let mut story = Story::new(Kind::Main, self.first.clone(), None);
        // The codes before the text are read as if they were its start, and only their codes count.
        self.edges = self.first.margins;
        self.document.default_chars = self.first.chars();
        self.document.default_paras = self.first.paras();
        for (_, code) in codes(parts.first_codes()) {
            if matches!(
                code,
                Code::Group(..) | Code::Fixed(0xc3 | 0xc4, _) | Code::Single(0x81 | 0x82 | 0x8a | 0x8b)
            ) {
                self.code(code, &mut story, 0)?;
            }
        }
        story = Story {
            state: story.state,
            columns: story.columns,
            ..Story::new(Kind::Main, self.first.clone(), None)
        };
        // What is on one page from the start on is so in the text, and not in headers or notes.
        self.first = State { is_block: false, ..story.state.clone() };
        self.document.default_chars = self.first.chars();
        self.document.default_paras = self.first.paras();
        self.edges = self.most_margins();

        self.text(&parts.text, &mut story, 0)?;
        self.finish(&mut story)?;
        let edges = self.edges;
        let pages = std::mem::replace(&mut self.pages, Pages::new());
        let (losses, budget) = (&mut self.losses, &mut self.budget);
        let mut lose = |what, how| losses.add(what, how, Where::Document);
        let document = &mut self.document;
        let (sections, even_pages_differ) = pages.end(story.blocks, edges, document, budget, &mut lose)?;
        (self.document.sections, self.document.even_pages_differ) = (sections, even_pages_differ);
        self.info();
        Ok(())
    }

    /// The margins that most letters have. Those of a table or of columns are not among them.
    fn most_margins(&mut self) -> [i32; 2] {
        let mut counts: Vec<([i32; 2], usize)> = Vec::new();
        let mut now = self.first.margins;
        let mut add = |margins: [i32; 2], count: usize| {
            if let Some(known) = counts.iter_mut().find(|known| known.0 == margins) {
                known.1 += count;
            } else if counts.len() < 256 {
                // A text has not more than some; with very many of them the first ones do.
                counts.push((margins, count));
            }
        };
        for (_, code) in codes(&self.parts.text) {
            match code {
                Code::Letters(letters) => add(now, letters.len()),
                Code::Group(0xd0, 1, data) if data.len() >= 8 => now = [number(data, 4), number(data, 6)],
                _ => {}
            }
        }
        counts.iter().rev().max_by_key(|count| count.1).map_or(self.first.margins, |count| count.0)
    }

    /// The edges of the text on the page.
    fn main_edges(&self) -> Edges {
        self.pages.edges(self.edges)
    }

    fn info(&mut self) {
        let Some(summary) = self.parts.summary() else { return };
        let mut text = |bytes: &[u8]| {
            let mut out = String::new();
            for (_, code) in codes(bytes) {
                match code {
                    Code::Letters(letters) => out.push_str(&String::from_utf8_lossy(letters)),
                    Code::Fixed(0xc0, data) => match letter(data) {
                        Some(letter) => out.push_str(letter),
                        None => self.losses.add(What::Character, How::Dropped, Where::Document),
                    },
                    Code::Single(0x0a | 0x0d) => out.push('\n'),
                    Code::Single(0xa0) => out.push('\u{a0}'),
                    Code::Single(0xa9) => out.push('-'),
                    _ => {}
                }
            }
            Some(out).filter(|out| !out.is_empty())
        };
        self.document.info = Info {
            title: text(summary.name),
            subject: text(summary.subject),
            author: text(summary.author),
            keywords: text(summary.keywords),
            comment: text(summary.remarks),
        };
        for rest in [summary.date, summary.kind, summary.typist, summary.account] {
            if !rest.is_empty() {
                self.losses.add(What::Info, How::Dropped, Where::Document);
            }
        }
    }

    /// Reads codes into a text.
    fn text(&mut self, text: &[u8], story: &mut Story, depth: usize) -> Result<(), Error> {
        self.budget.depth(depth)?;
        for (_, code) in codes(text) {
            self.budget.work(1 + code.len())?;
            self.code(code, story, depth)?;
        }
        Ok(())
    }

    /// Ends a text, with all that is open in it.
    fn finish(&mut self, story: &mut Story) -> Result<(), Error> {
        while !story.frames.is_empty() {
            self.end_frame(story)?;
        }
        // Below a table the text goes on, if only with a line that has nothing.
        let is_below = story.kind == Kind::Main && matches!(story.blocks.last(), Some(Block::Table(_)));
        if story.open.state.is_some() || story.is_new_line || story.blocks.is_empty() || is_below {
            story.is_last = story.kind != Kind::Main;
            self.close(story)?;
        }
        Ok(())
    }

    /// Reads a text that stands by itself, such as that of a note.
    fn story(
        &mut self,
        text: &[u8],
        kind: Kind,
        edges: Option<Edges>,
        depth: usize,
    ) -> Result<Vec<Block>, Error> {
        let mut story = Story::new(kind, self.first.clone(), edges);
        self.text(text, &mut story, depth + 1)?;
        self.finish(&mut story)?;
        Ok(story.blocks)
    }

    fn code(&mut self, code: Code<'_>, story: &mut Story, depth: usize) -> Result<(), Error> {
        match code {
            Code::Letters(letters) => {
                // They are ASCII.
                self.letters(story, std::str::from_utf8(letters).unwrap_or_default())
            }
            Code::Single(byte) => {
                self.single(byte, story)?;
                // A page ends here by itself: at a line, a paragraph, a hyphen or the last of the columns.
                if matches!(byte, 0x0b | 0x8c | 0x91 | 0x92 | 0x95 | 0xab | 0xae | 0xb0)
                    && story.kind == Kind::Main
                {
                    self.pages.flow();
                }
                Ok(())
            }
            // It ends the text of some headers.
            Code::Stray(0) => Ok(()),
            Code::Stray(_) => {
                self.lose(What::Damage, How::Dropped);
                Ok(())
            }
            Code::Fixed(code, data) => self.fixed(code, data, story),
            Code::Group(group, which, data) => self.group(group, which, data, story, depth),
        }
    }

    // What is in a paragraph.

    /// Puts letters at the end of the paragraph.
    fn letters(&mut self, story: &mut Story, letters: &str) -> Result<(), Error> {
        self.begin(story)?;
        self.budget.memory(letters.len())?;
        story.open.has_text = true;
        self.dress(story);
        let Story { dress, open: Open { inlines, .. }, .. } = story;
        if let Some(Inline { props, kind: InlineKind::Text(text), .. }) = inlines.last_mut()
            && Some(&*props) == dress.as_ref()
        {
            text.push_str(letters);
            return Ok(());
        }
        let props = dress.clone().unwrap_or_default();
        self.budget.memory(size_of::<Inline>())?;
        inlines.push(Inline { props, ..Inline::text(letters) });
        Ok(())
    }

    /// Puts something else there.
    fn put(&mut self, story: &mut Story, kind: InlineKind) -> Result<(), Error> {
        self.begin(story)?;
        self.budget.memory(size_of::<Inline>())?;
        let props = self.dress(story).clone();
        story.open.inlines.push(Inline { props, ..Inline::new(kind) });
        Ok(())
    }

    /// Puts a tab, with a line below it only if this says so of tabs.
    fn put_tab(&mut self, story: &mut Story) -> Result<(), Error> {
        self.put(story, InlineKind::Tab)?;
        if story.state.underlines & 2 == 0
            && let Some(Inline { props, .. }) = story.open.inlines.last_mut()
        {
            props.underline = Some(Underline::None);
            *props = props.without(&self.document.default_chars);
        }
        Ok(())
    }

    /// How characters look here.
    fn dress<'s>(&self, story: &'s mut Story) -> &'s CharProps {
        story.dress.get_or_insert_with(|| story.state.chars().without(&self.document.default_chars))
    }

    /// The end of a line of which the paragraph goes on. A space at that place is not in the file.
    fn soft_return(&mut self, story: &mut Story) -> Result<(), Error> {
        story.open.end_line();
        let Some(Inline { kind, .. }) = story.open.inlines.last() else { return Ok(()) };
        if let InlineKind::Text(text) = kind {
            // After a hyphen in a word there was no space.
            let mut back = text.chars().rev();
            if back.next() == Some('-') && back.next().is_some_and(char::is_alphanumeric) {
                return Ok(());
            }
        }
        // Nor is there one after a tab, or at the start of a column.
        if matches!(kind, InlineKind::Tab | InlineKind::Break(_)) { Ok(()) } else { self.letters(story, " ") }
    }

    /// Something starts here, a paragraph or a table: now it is known on which page it is.
    fn begin(&mut self, story: &mut Story) -> Result<(), Error> {
        if story.open.state.is_some() {
            return Ok(());
        }
        story.open.state = Some(story.state.clone());
        story.is_new_line = false;
        if story.kind == Kind::Main && story.frames.is_empty() {
            let start = self.pages.start(&mut story.blocks, true, &mut self.budget)?;
            story.open.starts_page = start == Start::NewPage;
        }
        if std::mem::take(&mut story.is_new_column) {
            self.put(story, InlineKind::Break(Break::Column))?;
        }
        Ok(())
    }

    /// Between what a paragraph stands here.
    fn room(&self, story: &Story, state: &State) -> Room {
        let alone = |edges: Edges| Room { edges, margins: edges, columns: Vec::new(), may_move: false };
        match story.frames.last() {
            Some(Frame::Table { table, .. }) => return alone(table.edges()),
            Some(Frame::Parallel { columns, cells, .. }) => {
                return alone(columns.edges[cells.len().min(columns.edges.len() - 1)]);
            }
            None => {}
        }
        if let Some(edges) = story.edges {
            return alone(edges);
        }
        if story.kind == Kind::Main
            && let Some(columns) = &self.pages.next.columns
        {
            let edges = columns.edges.clone();
            return Room { edges: edges[0], margins: edges[0], columns: edges, may_move: false };
        }
        // Headers and notes are between the edges of their pages, which are known at the end.
        let may_move = story.kind != Kind::Main;
        let margins = self.pages.edges(state.margins);
        Room { edges: self.main_edges(), margins, columns: Vec::new(), may_move }
    }

    /// Ends the paragraph.
    fn close(&mut self, story: &mut Story) -> Result<(), Error> {
        self.begin(story)?;
        self.budget.memory(size_of::<Block>())?;
        let open = std::mem::take(&mut story.open);
        if open.is_box {
            if open.inlines.is_empty() && !story.after.is_empty() {
                // The line has only a box, and its text is there already.
                let Room { edges, margins, .. } =
                    self.room(story, open.state.as_ref().unwrap_or(&story.state));
                move_right(&mut story.after, length(margins[0] - edges[0]));
                story.blocks.append(&mut story.after);
                self.paragraph += 1;
                return Ok(());
            }
            self.lose(What::Object, How::Replaced);
        }
        let state = open.state.as_ref().unwrap_or(&story.state);
        let room = self.room(story, state);
        let is_held = std::mem::take(&mut story.is_held);
        let is_kept = is_held || state.is_block && story.state.is_block;
        let (losses, at) = (&mut self.losses, Where::Paragraph(self.paragraph));
        let mut lose = |what, how| losses.add(what, how, at);
        let default = &self.document.default_paras;
        let mut paragraph = story::paragraph(open, &story.state, &room, default, &mut lose);
        self.budget.memory(paragraph.props.tabs.iter().flatten().count() * size_of::<TabStop>())?;
        paragraph.mark = self.dress(story).clone();
        paragraph.props.keep_with_next = is_kept.then_some(true);
        if std::mem::take(&mut story.is_last) {
            // The room below is of a hard return, and there is none.
            paragraph.props.below = Some(Length::ZERO).filter(|zero| default.below != Some(*zero));
        }
        if !story.frames.is_empty() {
            // In a table that holds for its rows.
            paragraph.props.keep_together = None;
        }
        story.blocks.push(Block::Paragraph(paragraph));
        story.blocks.append(&mut story.after);
        self.paragraph += 1;
        Ok(())
    }

    /// Ends the paragraph if there is something in it.
    fn close_any(&mut self, story: &mut Story) -> Result<(), Error> {
        if story.open.state.is_some() { self.close(story) } else { Ok(()) }
    }

    // Tables and columns.

    /// Ends the innermost table or row of parallel columns.
    fn end_frame(&mut self, story: &mut Story) -> Result<(), Error> {
        self.close_cell(story)?;
        self.budget.memory(size_of::<Block>())?;
        story.is_new_line = false;
        match story.frames.pop() {
            Some(Frame::Table { mut table, before, alignment }) => {
                table.end_row();
                story.blocks = before;
                (story.state.alignment, story.state.cell, story.dress) = (alignment, 0, None);
                let table = table.end();
                if !table.rows.is_empty() {
                    story.blocks.push(Block::Table(table));
                }
            }
            Some(Frame::Parallel { columns, cells, before }) => {
                story.blocks = before;
                let left = length(columns.edges[0][0] - self.main_edges()[0]);
                let mut row = Row { cells, left, keep_together: columns.is_kept, ..Row::default() };
                let missing = columns.edges.len().saturating_sub(row.cells.len());
                self.budget.memory(size_of::<Row>() + missing * size_of::<(Cell, Block)>())?;
                let widths = table::cell_widths(&columns.edges);
                row.cells.extend(widths.skip(row.cells.len()).map(|width| Cell {
                    width: length(width),
                    blocks: vec![Block::Paragraph(Paragraph::default())],
                    ..Cell::default()
                }));
                match story.blocks.last_mut() {
                    Some(Block::Table(table)) if table::is_like(table, &row) => table.rows.push(row),
                    _ => story.blocks.push(Block::Table(Table { rows: vec![row] })),
                }
            }
            None => {}
        }
        Ok(())
    }

    /// Ends the cell that the text is in.
    fn close_cell(&mut self, story: &mut Story) -> Result<(), Error> {
        if matches!(story.frames.last(), Some(Frame::Table { table, .. }) if !table.has_cell()) {
            return Ok(());
        }
        if story.open.state.is_some()
            || story.is_new_line
            || !matches!(story.blocks.last(), Some(Block::Paragraph(_)))
        {
            story.is_last = true;
            self.close(story)?;
        }
        self.budget.memory(size_of::<Cell>())?;
        match story.frames.last_mut() {
            Some(Frame::Table { table, .. }) => table.end_cell(std::mem::take(&mut story.blocks)),
            Some(Frame::Parallel { columns, cells, .. }) => {
                let width = table::cell_widths(&columns.edges).nth(cells.len()).unwrap_or(0);
                let blocks = std::mem::take(&mut story.blocks);
                cells.push(Cell { width: length(width), blocks, ..Cell::default() });
            }
            None => {}
        }
        Ok(())
    }

    /// Something other than a paragraph starts here.
    fn start_frame(&mut self, story: &mut Story) -> Result<(), Error> {
        if story.is_new_column {
            // It starts before the table, not in it.
            self.close(story)?;
        }
        self.close_any(story)?;
        story.is_new_line = false;
        self.budget.depth(story.frames.len())?;
        if story.kind == Kind::Main && story.frames.is_empty() {
            self.pages.start(&mut story.blocks, false, &mut self.budget)?;
        }
        Ok(())
    }

    fn columns_on(&mut self, story: &mut Story) -> Result<(), Error> {
        self.close_any(story)?;
        let Some(columns) = story.columns.clone().filter(|columns| columns.edges.len() > 1) else {
            self.lose(What::Section, How::Dropped);
            return Ok(());
        };
        if columns.is_parallel {
            self.start_frame(story)?;
            let before = std::mem::take(&mut story.blocks);
            story.frames.push(Frame::Parallel { columns, cells: Vec::new(), before });
        } else if story.kind == Kind::Main && story.frames.is_empty() {
            let width = |edges: &Edges| edges[1] - edges[0];
            if columns.edges.iter().any(|edges| (width(edges) - width(&columns.edges[0])).abs() > 12) {
                self.lose(What::Section, How::Approximated);
            }
            self.pages.next.columns = Some(columns);
        } else {
            self.lose(What::Section, How::Dropped);
        }
        Ok(())
    }

    fn columns_off(&mut self, story: &mut Story) -> Result<(), Error> {
        if let Some(at) = story.frames.iter().rposition(|frame| matches!(frame, Frame::Parallel { .. })) {
            while story.frames.len() > at {
                self.end_frame(story)?;
            }
        } else if story.kind == Kind::Main && self.pages.next.columns.is_some() {
            self.close_any(story)?;
            story.is_new_line = false;
            self.pages.next.columns = None;
            story.is_new_column = false;
        }
        Ok(())
    }

    /// A new page, or in columns a new column.
    fn hard_page(&mut self, story: &mut Story) -> Result<(), Error> {
        if let Some(Frame::Parallel { columns, cells, .. }) = story.frames.last() {
            let is_last = cells.len() + 1 >= columns.edges.len();
            let columns = columns.clone();
            if is_last {
                // On to the first column again, below what is in them.
                self.end_frame(story)?;
                let before = std::mem::take(&mut story.blocks);
                story.frames.push(Frame::Parallel { columns, cells: Vec::new(), before });
            } else {
                self.close_cell(story)?;
            }
            return Ok(());
        }
        if story.kind != Kind::Main || !story.frames.is_empty() {
            return self.close(story);
        }
        if self.pages.next.columns.is_some() {
            if story.open.state.is_some() || story.is_new_line || story.is_new_column {
                self.close(story)?;
            }
            (story.is_new_column, story.is_new_line) = (true, true);
            return Ok(());
        }
        // A line without anything is a line too, and so is a page.
        if story.open.state.is_some() || story.is_new_line || self.pages.is_fresh() {
            self.close(story)?;
        }
        not_with_next(story.blocks.last_mut().map(std::slice::from_mut).unwrap_or_default());
        self.pages.break_page();
        story.is_new_line = true;
        Ok(())
    }

    // The codes.

    fn single(&mut self, byte: u8, story: &mut Story) -> Result<(), Error> {
        match byte {
            0x02 => {
                story.open.has_text = true;
                return self.put(story, pages::number().kind);
            }
            0x0a | 0x8c => {
                self.close(story)?;
                story.is_new_line = true;
            }
            0x0b | 0x0d => return self.soft_return(story),
            0x0c => return self.hard_page(story),
            0x81 | 0x82 => {
                story.state.alignment = if byte == 0x81 { Alignment::Justify } else { Alignment::Left };
            }
            0x86 => self.lose(What::Section, How::Dropped),
            0x87 => return self.columns_on(story),
            0x88 | 0xaf | 0xb0 => return self.columns_off(story),
            0x8a | 0x8b => story.state.no_lone_lines = byte == 0x8a,
            0x8d if story.kind == Kind::Note => {
                story.open.has_text = true;
                return self.put(story, InlineKind::NoteNumber);
            }
            // The number of a box, in its caption.
            0x8e => self.lose(What::Field, How::Dropped),
            0xa0 => return self.letters(story, "\u{a0}"),
            // A line or a page that ends where the text has a space of its own, or none.
            0x90 | 0x91 => story.open.end_line(),
            0x93 => return self.letters(story, "\u{200b}"),
            0x94 | 0x95 => {
                self.letters(story, "\u{200b}")?;
                story.open.end_line();
            }
            0xa9 => return self.letters(story, "-"),
            0xac => return self.letters(story, "\u{ad}"),
            0xaa | 0xab | 0xad | 0xae => {
                // At the end of a line or a page, that are ends of a line by themselves.
                self.letters(story, if byte < 0xac { "-" } else { "\u{ad}" })?;
                story.open.end_line();
            }
            // Codes for merging, and for working out numbers.
            0x01..0x20 | 0xa1..=0xa8 | 0xb1 => self.lose(What::Field, How::Dropped),
            // Marks for the program itself, and hyphenation.
            _ => {}
        }
        Ok(())
    }

    fn fixed(&mut self, code: u8, data: &[u8], story: &mut Story) -> Result<(), Error> {
        match code {
            0xc0 => match letter(data) {
                Some(letter) => self.letters(story, letter),
                None => {
                    self.lose(What::Character, How::Replaced);
                    self.letters(story, "\u{fffd}")
                }
            },
            0xc1 => self.jump(data, story),
            0xc2 => self.indent(data, story),
            0xc3 | 0xc4 => {
                let bit = 1u16.checked_shl(data[0].into()).unwrap_or(0);
                if bit == state::REDLINE && code == 0xc3 {
                    self.lose(What::Revision, How::Dropped);
                }
                if code == 0xc3 {
                    story.state.attributes |= bit;
                } else {
                    story.state.attributes &= !bit;
                }
                story.dress = None;
                Ok(())
            }
            0xc5 => {
                story.state.is_block = data[0] == 0;
                if data[0] != 0 && story.open.state.is_none() {
                    // What comes next is not with the last one.
                    let last = story.blocks.last_mut().map(std::slice::from_mut).unwrap_or_default();
                    not_with_next(last);
                }
                Ok(())
            }
            // What stands here in a line, and what if a word breaks here.
            0xc7 => match [data[1], data[2]] {
                [0, 0] => Ok(()),
                [b' '..=b'~', 0] => self.letters(story, std::str::from_utf8(&data[1..2]).unwrap_or_default()),
                _ => self.fixed(0xc0, &data[1..3], story),
            },
            // The end of an indent, that comes with the end of the paragraph.
            _ => Ok(()),
        }
    }

    /// A tab, or a code for text that is in the middle, right or back to the left.
    fn jump(&mut self, data: &[u8], story: &mut Story) -> Result<(), Error> {
        let (flags, target) = (data[0], number(data, 3));
        let margins = self.room(story, &story.state).margins;
        let place = story.open.place(margins[0]);
        let is_between = flags & 0x20 != 0;
        let ruler = &story.state.ruler;
        let kind = match flags >> 6 {
            0 => TabKind::Left,
            1 if is_between || flags & 8 != 0 => TabKind::Right,
            1 => TabKind::Decimal,
            3 => TabKind::Center,
            _ => {
                if story.open.has_text {
                    self.lose(What::ParagraphFormat, How::Dropped);
                } else {
                    // Zero says nothing, so the edge of the paper is one.
                    let to = match target {
                        0 => ruler.before(margins[0], place),
                        1 => 0,
                        target => target,
                    };
                    self.begin(story)?;
                    story.open.clear_start();
                    story.open.start = Some(to);
                }
                return Ok(());
            }
        };
        let target = match kind {
            _ if target > 0 => target,
            TabKind::Center if is_between => (margins[0] + margins[1]) / 2,
            TabKind::Right if is_between => margins[1],
            _ => ruler.after(margins[0], place),
        };
        self.begin(story)?;
        let has_dots = flags & 0x10 != 0;
        let at = story.open.inlines.len();
        story.open.jumps.push(Jump { at, kind, target, has_dots, is_between });
        story.open.has_text |= kind != TabKind::Left || has_dots;
        self.budget.memory(size_of::<Jump>())?;
        self.put_tab(story)
    }

    /// The rest of the paragraph starts at a tab stop.
    fn indent(&mut self, data: &[u8], story: &mut Story) -> Result<(), Error> {
        let (more, target) = (number(data, 1), number(data, 5));
        let margins = self.room(story, &story.state).margins;
        let place = story.open.place(margins[0]);
        let target = if target > 0 { target } else { story.state.ruler.after(margins[0], place) };
        self.begin(story)?;
        if data[0] & 1 != 0 {
            let more = if more > 0 { more } else { target - story.open.left.unwrap_or(margins[0]) };
            story.open.right = story.open.right.saturating_add(more.max(0));
        }
        if !story.open.has_text {
            story.open.clear_start();
            (story.open.start, story.open.left) = (Some(target), Some(target));
            return Ok(());
        }
        let has_dots = data[0] & 0x10 != 0;
        let at = story.open.inlines.len();
        story.open.jumps.push(Jump { at, kind: TabKind::Left, target, has_dots, is_between: false });
        if story.open.lines == 0 {
            story.open.left = Some(target);
        } else {
            // It holds for the lines after it only.
            self.lose(What::ParagraphFormat, How::Dropped);
        }
        self.budget.memory(size_of::<Jump>())?;
        self.put_tab(story)
    }

    fn group(
        &mut self,
        group: u8,
        which: u8,
        data: &[u8],
        story: &mut Story,
        depth: usize,
    ) -> Result<(), Error> {
        if story.state.change(group, which, data) {
            story.dress = None;
            return Ok(());
        }
        let is_page = story.kind == Kind::Main;
        let next = &mut self.pages.next;
        match (group, which) {
            (0xd0, 5) if is_page && data.len() >= 8 => {
                (next.top, next.bottom) = (number(data, 4), number(data, 6));
            }
            (0xd0, 7) if is_page => {
                let kept_away = data.get(1).copied().unwrap_or(0);
                // In the middle of a page it does nothing.
                if self.pages.is_fresh() && kept_away & 0x80 == 0 {
                    self.pages.kept_away |= kept_away;
                }
            }
            (0xd0, 8) if is_page => next.number = data.get(3).copied().filter(|n| *n <= 8).unwrap_or(0),
            (0xd0, 11) if is_page => {
                let paper = [number(data, 144), number(data, 142)];
                if paper.iter().all(|&side| side >= HALF_INCH) {
                    next.paper = paper;
                }
            }
            (0xd1, 1) => {
                if let Some(font) = self.fonts.of_code(data) {
                    story.state.font = Rc::new(font);
                    story.dress = None;
                }
            }
            (0xd2, 1) => story.columns = columns(data).map(Rc::new),
            (0xd2, 11) => self.definition = Definition::of_code(data).map(Rc::new),
            (0xd3, 4) if is_page => {
                let number = word(data, 2).unwrap_or(1);
                if number & 0x8000 != 0 || data.get(5) == Some(&1) {
                    self.lose(What::Section, How::Approximated);
                }
                self.pages.number = Some(u32::from(number & 0x7fff));
            }
            (0xd3, 7) if is_page => self.pages.is_odd = data.get(2).map(|&flag| flag != 0),
            (0xd3, 18) if is_page => {
                let style = before_zero(data.get(30..60).unwrap_or_default());
                let mut story = Story::new(Kind::Other, self.first.clone(), None);
                self.text(style, &mut story, depth + 1)?;
                self.pages.next.number_style = Rc::new(story.open.inlines);
            }
            // The numbers of notes, and lines with numbers.
            (0xd3, 2 | 3) | (0xd2, 3 | 4) => self.lose(What::Note, How::Approximated),
            (0xd3, 5) => self.lose(What::Section, How::Dropped),
            // Text at a place of its own.
            (0xd3, 6) => self.lose(What::ParagraphFormat, How::Dropped),
            // What a number is put on in its column: a point or a comma, or something else.
            (0xd3, 0) if !matches!(data.get(2), Some(b'.' | b',')) => {
                self.lose(What::ParagraphFormat, How::Approximated);
            }
            // How wide letters and spaces are, in percents, and pairs of letters that come closer.
            (0xd3, 10) if [4, 6].iter().any(|&at| !matches!(number(data, at), 0 | 100)) => {
                self.lose(What::CharacterFormat, How::Dropped);
            }
            (0xd9, 3) if data.get(1) == Some(&1) => self.lose(What::CharacterFormat, How::Dropped),
            (0xd9, 6) => self.lose(What::CharacterFormat, How::Dropped),
            // From right to left.
            (0xd3, 19) if data.get(1).is_some_and(|to| to & 2 != 0) => {
                self.lose(What::ParagraphFormat, How::Dropped);
            }
            // What only a printer knows, and what only another version does.
            (0xd9, 0 | 7) => self.lose(What::Own, How::Dropped),
            // Text that is not shown, as it does not fit in its cell.
            (0xd4, 4) => self.lose(What::Character, How::Dropped),
            (0xd5, 0..=3) => return self.band(which, data, story, depth),
            (0xd6, 0 | 1) => return self.note(which, data, story, depth),
            // Marks for a table of contents, a list or a reference.
            (0xd7, 0 | 8) => self.lose(What::Bookmark, How::Dropped),
            (0xd7, 7) => {
                self.lose(What::Field, How::Replaced);
                let name = before_zero(data.get(1..).unwrap_or_default());
                if let Some(shown) = data.get(name.len() + 2..) {
                    return self.text(shown, story, depth + 1);
                }
            }
            (0xd7, 1) => {}
            (0xd7, _) => self.lose(What::Field, How::Dropped),
            (0xd8, 0) => {
                let is_time = !data.iter().any(|byte| (b'1'..=b'6').contains(byte));
                let kind = if is_time { FieldKind::Time } else { FieldKind::Date };
                story.open.has_text = true;
                return self.put(story, InlineKind::Field(Field { kind, result: Vec::new() }));
            }
            (0xd8, 1) => {
                self.lose(What::List, How::Replaced);
                return self.text(data.get(17..).unwrap_or_default(), story, depth + 1);
            }
            (0xd8, 2) => {
                // Characters on top of each other.
                let text = data.get(2..).unwrap_or_default();
                if let Some(letter) = on_top(text) {
                    return self.letters(story, &letter);
                }
                self.lose(What::Character, How::Approximated);
                return self.text(text, story, depth + 1);
            }
            (0xd8, 3) => return self.text(data, story, depth + 1),
            // So many lines from here on stay on one page.
            (0xd9, 1) => story.is_held = true,
            (0xd9, 2) => self.lose(What::Comment, How::Dropped),
            (0xda, 0..=4) => return self.a_box(data, story, depth),
            (0xda, _) => self.lose(What::Object, How::Dropped),
            (0xdb, 0 | 2) => self.lose(What::Style, How::Replaced),
            (0xdc, 0) => self.cell(data, story)?,
            (0xdc, 1) | (0xdd, 1 | 3) => {
                self.row(data, story)?;
                if group == 0xdd && is_page {
                    self.pages.flow();
                }
                // After a hard page.
                story.open.starts_page = which == 3 && !story.frames.is_empty();
            }
            (0xdc, 2) | (0xdd, 2) => {
                if let Some(at) = story.frames.iter().rposition(|frame| matches!(frame, Frame::Table { .. }))
                {
                    while story.frames.len() > at {
                        self.end_frame(story)?;
                    }
                }
                if group == 0xdd && is_page {
                    self.pages.flow();
                }
            }
            // A formula as it was typed, with its length before it.
            (0xdf, 0) => {
                let (len, text) = (number(data, 6) as usize, data.get(8..).unwrap_or_default());
                return self.text(&text[..len.min(text.len())], story, depth + 1);
            }
            (0xde, _) => self.lose(What::Field, How::Dropped),
            (0xd0..=0xd9 | 0xdb, _) => {}
            _ => self.lose(What::Unknown, How::Dropped),
        }
        Ok(())
    }

    fn band(&mut self, which: u8, data: &[u8], story: &mut Story, depth: usize) -> Result<(), Error> {
        if story.kind != Kind::Main {
            return Ok(());
        }
        let pages = data.get(7).copied().unwrap_or(0) & 7;
        let blocks = match data.get(18..) {
            Some(text) if pages != 0 => self.story(text, Kind::Other, None, depth)?,
            _ => Vec::new(),
        };
        let band = (!pages::is_blank(&blocks)).then(|| Band::new(pages, number(data, 8), blocks));
        self.pages.next.bands[usize::from(which)] = band;
        Ok(())
    }

    fn note(&mut self, which: u8, data: &[u8], story: &mut Story, depth: usize) -> Result<(), Error> {
        let (kind, from) = match which {
            0 => (NoteKind::Footnote, 15 + 2 * usize::from(data.get(3).copied().unwrap_or(0))),
            _ => (NoteKind::Endnote, 7),
        };
        if story.kind == Kind::Note {
            self.lose(What::Note, How::Dropped);
            return Ok(());
        }
        let blocks = self.story(data.get(from..).unwrap_or_default(), Kind::Note, None, depth)?;
        self.budget.memory(size_of::<Note>())?;
        let id = NoteId(u32::try_from(self.document.notes.len()).unwrap_or(u32::MAX));
        self.document.notes.push(Note { kind, blocks, ..Note::default() });
        story.open.has_text = true;
        let is_super = Position::Super;
        self.put(story, InlineKind::Note(id))?;
        if let Some(note) = story.open.inlines.last_mut() {
            note.props.position = Some(is_super);
        }
        Ok(())
    }

    /// A box with a picture, a text or a formula.
    fn a_box(&mut self, data: &[u8], story: &mut Story, depth: usize) -> Result<(), Error> {
        const CAPTION: usize = 117;
        let Some((head, rest)) = data.split_at_checked(CAPTION) else {
            self.lose(What::Damage, How::Dropped);
            return Ok(());
        };
        let (caption, text) = rest.split_at(usize::from(word(head, 115).unwrap_or(0)).min(rest.len()));
        let size = |shown: usize, wanted: usize| match number(head, shown) {
            0 => number(head, wanted),
            shown => shown,
        };
        let (width, height) = (size(4, 103), size(6, 105));
        let left = self.first.margins[0];
        let inside = number(head, 20) + number(head, 22);
        let edges = [left, left + (width - inside).max(HALF_INCH)];
        match head[48] {
            // Pictures that are in the file, whatever they were before WordPerfect took them in.
            128.. | 2 => match self.picture(number(head, 109))? {
                Some(picture) => {
                    if head[2] & 3 != 2 {
                        self.lose(What::Picture, How::Approximated);
                    }
                    let size = |n: i32| (n > 0).then(|| length(n));
                    let (width, height) = (size(width), size(height));
                    let placed =
                        PlacedPicture { picture, width, height, crop: Sides::default(), description: None };
                    story.open.has_text = true;
                    self.put(story, InlineKind::Picture(placed))?;
                }
                None => self.lose(What::Picture, How::Dropped),
            },
            8 => {
                self.lose(What::Object, How::Replaced);
                self.text(text, story, depth + 1)?;
            }
            16 if !text.is_empty() => {
                self.begin(story)?;
                // Like a letter, in a line.
                story.open.is_box = head[2] & 3 == 2;
                if !story.open.is_box {
                    self.lose(What::Object, How::Replaced);
                }
                let blocks = self.story(text, Kind::Other, Some(edges), depth)?;
                story.after.extend(blocks);
            }
            _ => self.lose(What::Object, How::Dropped),
        }
        if !caption.is_empty() {
            self.begin(story)?;
            let blocks = self.story(caption, Kind::Other, Some(edges), depth)?;
            story.after.extend(blocks);
        }
        Ok(())
    }

    /// The picture with this number in the file.
    fn picture(&mut self, number: i32) -> Result<Option<PictureId>, Error> {
        let number = number as u16;
        if let Some(&known) = self.pictures.get(&number) {
            return Ok(Some(known));
        }
        let Some(data) = self.parts.pictures.get(usize::from(number)) else { return Ok(None) };
        self.budget.memory(size_of::<Picture>() + crate::WPG_HEAD.len() + data.len())?;
        // The file has it without the head that a file of its own has.
        let data: Arc<[u8]> = [&crate::WPG_HEAD[..], data].concat().into();
        let id = PictureId(u32::try_from(self.document.pictures.len()).unwrap_or(u32::MAX));
        self.document.pictures.push(Picture { kind: PictureKind::Wpg, data });
        self.pictures.insert(number, id);
        Ok(Some(id))
    }

    fn row(&mut self, data: &[u8], story: &mut Story) -> Result<(), Error> {
        if matches!(story.frames.last(), Some(Frame::Table { .. })) {
            self.close_cell(story)?;
        } else {
            let Some(definition) = self.definition.clone() else {
                self.lose(What::Table, How::Dropped);
                return Ok(());
            };
            self.start_frame(story)?;
            let edge = self.room(story, &story.state).edges[0];
            let before = std::mem::take(&mut story.blocks);
            let table = Box::new(TableFrame::new(definition, edge));
            story.frames.push(Frame::Table { table, before, alignment: story.state.alignment });
        }
        self.budget.memory(size_of::<Row>())?;
        if let Some(Frame::Table { table, .. }) = story.frames.last_mut() {
            table.end_row();
            table.start_row(data);
        }
        Ok(())
    }

    fn cell(&mut self, data: &[u8], story: &mut Story) -> Result<(), Error> {
        if !matches!(story.frames.last(), Some(Frame::Table { .. })) {
            // Without a table it is only text that starts somewhere else.
            self.lose(What::Table, How::Dropped);
            return self.close_any(story);
        }
        self.close_cell(story)?;
        if let Some(Frame::Table { table, alignment, .. }) = story.frames.last_mut() {
            let (attributes, place) = table.start_cell(data);
            story.state.cell = attributes;
            story.state.alignment = match place {
                0 => Alignment::Left,
                1 => Alignment::Justify,
                2 => Alignment::Center,
                3 => Alignment::Right,
                _ => *alignment,
            };
            story.dress = None;
            if place == 4 {
                self.lose(What::ParagraphFormat, How::Approximated);
            }
        }
        Ok(())
    }
}

/// The columns that a code defines, if there are.
fn columns(data: &[u8]) -> Option<Defined> {
    let kind = *data.get(97)?;
    let edges = data.get(98..)?.as_chunks::<4>().0.iter().take(usize::from(kind & 0x1f).min(24));
    let edges: Vec<Edges> = edges.map(|b| [number(b, 0), number(b, 2)]).collect();
    // Each is at the right of the one before.
    let is_right = edges.iter().all(|column| column[0] < column[1])
        && edges.windows(2).all(|pair| pair[0][1] <= pair[1][0]);
    (is_right && !edges.is_empty()).then_some(Defined {
        edges,
        is_parallel: kind & 0xc0 != 0,
        is_kept: kind & 0x80 != 0,
    })
}

/// Moves what is in a box to where the line with it starts.
fn move_right(blocks: &mut [Block], by: Length) {
    if by == Length::ZERO {
        return;
    }
    for block in blocks {
        match block {
            Block::Paragraph(p) => p.props.left = Some(p.props.left.unwrap_or_default() + by),
            Block::Table(table) => story::move_table(table, by),
        }
    }
}

/// Paragraphs, or the last row of a table, are not kept with what comes after them.
fn not_with_next(blocks: &mut [Block]) {
    for block in blocks {
        match block {
            Block::Paragraph(p) => p.props.keep_with_next = None,
            Block::Table(table) => {
                let cells = table.rows.last_mut().into_iter().flat_map(|row| &mut row.cells);
                cells.for_each(|cell| not_with_next(&mut cell.blocks));
            }
        }
    }
}

/// The character of a code for one that ASCII does not have: its number, and its set.
fn letter(data: &[u8]) -> Option<&'static str> {
    // The characters that 5.1 added have numbers that 5.0 did not use.
    text_of(*data.get(1)?, data[0], Version::Five1)
}

/// What characters on top of each other are, if they are a letter with accents.
fn on_top(text: &[u8]) -> Option<String> {
    let mut out = String::new();
    let mut marks = String::new();
    for (_, code) in codes(text) {
        match code {
            Code::Letters(letters) => out.push_str(std::str::from_utf8(letters).ok()?),
            Code::Single(0xa9) => out.push('-'),
            Code::Fixed(0xc0, data) => match combining(*data.get(1)?, data[0], Version::Five1) {
                Some(mark) => marks.push_str(mark),
                None => out.push_str(letter(data)?),
            },
            _ => return None,
        }
    }
    (out.chars().count() == 1).then(|| out + &marks)
}
