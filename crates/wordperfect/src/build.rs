//! What makes a document out of what the codes of a text say, for all versions of the format.

pub(crate) mod pages;
pub(crate) mod state;
pub(crate) mod story;
pub(crate) mod table;

use std::collections::HashMap;

use docmeleon_core::{Budget, Error, How, Length, Limits, Losses, Place as Where, What};
use docmeleon_text::*;

use pages::{Pages, Start};
use state::{HALF_INCH, State, length};
use story::{Edges, Jump, Kind, Open, Room, Story};
use table::Frame;

/// A document on its way.
pub(crate) struct Builder {
    /// What holds before the text starts, and where notes and headers start with.
    pub(crate) first: State,
    /// The left and the right margin of most of the text: the right one from the right edge of the paper.
    pub(crate) edges: [i32; 2],
    /// The pictures that are in the document.
    pub(crate) pictures: HashMap<u16, PictureId>,
    pub(crate) pages: Pages,
    pub(crate) document: Document,
    pub(crate) losses: Losses,
    pub(crate) budget: Budget,
    pub(crate) paragraph: u64,
}

impl Builder {
    pub(crate) fn new(first: State, limits: &Limits) -> Builder {
        Builder {
            first,
            edges: [0; 2],
            pictures: HashMap::new(),
            pages: Pages::new(),
            document: Document { default_tab: Some(length(HALF_INCH)), ..Document::default() },
            losses: Losses::new(),
            budget: Budget::new(limits),
            paragraph: 0,
        }
    }

    pub(crate) fn lose(&mut self, what: What, how: How) {
        self.losses.add(what, how, Where::Paragraph(self.paragraph));
    }

    /// The edges of the text on the page.
    pub(crate) fn main_edges(&self) -> Edges {
        self.pages.edges(self.edges)
    }

    /// Ends a text, with all that is open in it.
    pub(crate) fn finish(&mut self, story: &mut Story) -> Result<(), Error> {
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

    // What is in a paragraph.

    /// Puts letters at the end of the paragraph.
    pub(crate) fn letters(&mut self, story: &mut Story, letters: &str) -> Result<(), Error> {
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
    pub(crate) fn put(&mut self, story: &mut Story, kind: InlineKind) -> Result<(), Error> {
        self.begin(story)?;
        self.budget.memory(size_of::<Inline>())?;
        let props = self.dress(story).clone();
        story.open.inlines.push(Inline { props, ..Inline::new(kind) });
        Ok(())
    }

    /// Puts a tab, with a line below it only if this says so of tabs.
    pub(crate) fn put_tab(&mut self, story: &mut Story) -> Result<(), Error> {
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
    pub(crate) fn dress<'s>(&self, story: &'s mut Story) -> &'s CharProps {
        story.dress.get_or_insert_with(|| story.state.chars().without(&self.document.default_chars))
    }

    /// The end of a line of which the paragraph goes on. A space at that place is not in the file.
    pub(crate) fn soft_return(&mut self, story: &mut Story) -> Result<(), Error> {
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
        if matches!(kind, InlineKind::Tab | InlineKind::LineBreak | InlineKind::Break(_)) {
            Ok(())
        } else {
            self.letters(story, " ")
        }
    }

    /// Something starts here, a paragraph or a table: now it is known on which page it is.
    pub(crate) fn begin(&mut self, story: &mut Story) -> Result<(), Error> {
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
        if let Some(target) = story.link.clone() {
            // It goes on from the last paragraph.
            self.start_link(target, story)?;
        }
        Ok(())
    }

    /// Between what a paragraph stands here.
    pub(crate) fn room(&self, story: &Story, state: &State) -> Room {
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
    pub(crate) fn close(&mut self, story: &mut Story) -> Result<(), Error> {
        self.begin(story)?;
        self.budget.memory(size_of::<Block>())?;
        story.open.close_link();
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
    pub(crate) fn close_any(&mut self, story: &mut Story) -> Result<(), Error> {
        if story.open.state.is_some() { self.close(story) } else { Ok(()) }
    }

    /// Jumps to a place in the line, where the text goes on.
    pub(crate) fn jump(&mut self, jump: Jump, story: &mut Story) -> Result<(), Error> {
        self.begin(story)?;
        story.open.has_text |= jump.kind != TabKind::Left || jump.leader != TabLeader::None;
        story.open.jumps.push(Jump { at: story.open.inlines.len(), ..jump });
        self.budget.memory(size_of::<Jump>())?;
        self.put_tab(story)
    }

    /// The rest of the paragraph starts at this place.
    pub(crate) fn indent(&mut self, target: i32, leader: TabLeader, story: &mut Story) -> Result<(), Error> {
        self.begin(story)?;
        if !story.open.has_text {
            story.open.clear_start();
            (story.open.start, story.open.left) = (Some(target), Some(target));
            return Ok(());
        }
        let at = story.open.inlines.len();
        story.open.jumps.push(Jump { at, kind: TabKind::Left, target, leader, is_between: false });
        if story.open.lines == 0 {
            story.open.left = Some(target);
        } else {
            // It holds for the lines after it only.
            self.lose(What::ParagraphFormat, How::Dropped);
        }
        self.budget.memory(size_of::<Jump>())?;
        self.put_tab(story)
    }

    /// A link to this place starts.
    pub(crate) fn start_link(&mut self, target: String, story: &mut Story) -> Result<(), Error> {
        self.end_link(story)?;
        self.begin(story)?;
        self.budget.memory(target.len())?;
        story.open.link = Some(story.open.inlines.len());
        self.put(
            story,
            InlineKind::Field(Field { kind: FieldKind::Link(target.clone()), result: Vec::new() }),
        )?;
        story.link = Some(target);
        Ok(())
    }

    /// The link ends, if there is one.
    pub(crate) fn end_link(&mut self, story: &mut Story) -> Result<(), Error> {
        story.link = None;
        story.open.close_link();
        Ok(())
    }

    /// Puts the reference to a note with this text.
    pub(crate) fn note(
        &mut self,
        kind: NoteKind,
        blocks: Vec<Block>,
        story: &mut Story,
    ) -> Result<(), Error> {
        self.budget.memory(size_of::<Note>())?;
        let id = NoteId(u32::try_from(self.document.notes.len()).unwrap_or(u32::MAX));
        self.document.notes.push(Note { kind, blocks, ..Note::default() });
        story.open.has_text = true;
        self.put(story, InlineKind::Note(id))?;
        if let Some(note) = story.open.inlines.last_mut() {
            note.props.position = Some(Position::Super);
        }
        Ok(())
    }

    /// The picture with this number in the file, of which these are the bytes.
    pub(crate) fn picture(
        &mut self,
        number: u16,
        kind: PictureKind,
        data: &[&[u8]],
    ) -> Result<PictureId, Error> {
        if let Some(&known) = self.pictures.get(&number) {
            return Ok(known);
        }
        self.budget.memory(size_of::<Picture>() + data.iter().map(|part| part.len()).sum::<usize>())?;
        let id = PictureId(u32::try_from(self.document.pictures.len()).unwrap_or(u32::MAX));
        self.document.pictures.push(Picture { kind, data: data.concat().into() });
        self.pictures.insert(number, id);
        Ok(id)
    }

    /// Makes sections of the text of the document, which is all of it that is still to come.
    pub(crate) fn end(&mut self, blocks: Vec<Block>) -> Result<(), Error> {
        let pages = std::mem::replace(&mut self.pages, Pages::new());
        let (losses, budget) = (&mut self.losses, &mut self.budget);
        let mut lose = |what, how| losses.add(what, how, Where::Document);
        let (sections, even_pages_differ) =
            pages.end(blocks, self.edges, &mut self.document, budget, &mut lose)?;
        (self.document.sections, self.document.even_pages_differ) = (sections, even_pages_differ);
        Ok(())
    }

    // Tables and columns.

    /// Ends the innermost table or row of parallel columns.
    pub(crate) fn end_frame(&mut self, story: &mut Story) -> Result<(), Error> {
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
    pub(crate) fn close_cell(&mut self, story: &mut Story) -> Result<(), Error> {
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
    pub(crate) fn start_frame(&mut self, story: &mut Story) -> Result<(), Error> {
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

    pub(crate) fn columns_on(&mut self, story: &mut Story) -> Result<(), Error> {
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
            self.pages.next.columns = Some(columns);
        } else {
            self.lose(What::Section, How::Dropped);
        }
        Ok(())
    }

    pub(crate) fn columns_off(&mut self, story: &mut Story) -> Result<(), Error> {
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
    pub(crate) fn hard_page(&mut self, story: &mut Story) -> Result<(), Error> {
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
        if story.kind == Kind::Main && story.frames.is_empty() && self.pages.next.columns.is_some() {
            if story.open.state.is_some() || story.is_new_line || story.is_new_column {
                self.close(story)?;
            }
            (story.is_new_column, story.is_new_line) = (true, true);
            return Ok(());
        }
        self.new_page(story)
    }

    /// A new page, also in columns.
    pub(crate) fn new_page(&mut self, story: &mut Story) -> Result<(), Error> {
        if story.kind != Kind::Main || !story.frames.is_empty() {
            return self.close(story);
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
}

/// Moves what is in a box to where the line with it starts.
pub(crate) fn move_right(blocks: &mut [Block], by: Length) {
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
pub(crate) fn not_with_next(blocks: &mut [Block]) {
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
