//! What makes a document out of what the codes of a text say, for all versions of the format.

pub(crate) mod lies;
pub(crate) mod numbers;
pub(crate) mod pages;
pub(crate) mod state;
pub(crate) mod story;
pub(crate) mod styles;
pub(crate) mod table;

use std::collections::HashMap;
use std::sync::Arc;

use docmeleon_core::{Budget, Error, How, Length, Limits, Losses, Place as Where, What};
use docmeleon_text::*;

use numbers::{Numbers, TakenLabel};
use pages::{Pages, Start};
use state::{HALF_INCH, State, length};
use story::{Along, Edges, Jump, Kind, Open, Room, Rule, Story};
use styles::Styles;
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
    pub(crate) styles: Styles,
    pub(crate) numbers: Numbers,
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
            styles: Styles::default(),
            numbers: Numbers::default(),
            document: Document { default_tab: Some(length(HALF_INCH)), ..Document::default() },
            losses: Losses::new(),
            budget: Budget::new(limits),
            paragraph: 0,
        }
    }

    pub(crate) fn lose(&mut self, what: What, how: How) {
        self.losses.add(what, how, Where::Paragraph(self.paragraph));
    }

    /// Keeps what a file says of the family of a font that text may have. Where its name tells that, the name is right more often:
    /// WordPerfect for the Mac says of Geneva what is so of Courier.
    pub(crate) fn know_font(&mut self, name: Option<&Arc<str>>, family: FontFamily) -> Result<(), Error> {
        let Some(name) = name.filter(|_| family != FontFamily::Unknown) else { return Ok(()) };
        self.budget.work(1 + self.document.fonts.len())?;
        let is_known = self.document.fonts.iter().any(|font| font.name == *name);
        if !is_known && Font::by_name(name).family == FontFamily::Unknown {
            self.budget.memory(size_of::<Font>() + name.len())?;
            let is_fixed = Some(family == FontFamily::Modern);
            self.document.fonts.push(Font { name: name.clone(), family, is_fixed, other: None });
        }
        Ok(())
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
        if story.has_line() || story.is_new_line || story.blocks.is_empty() || is_below {
            story.is_last = story.kind != Kind::Main;
            return self.close(story);
        }
        self.no_line(story);
        Ok(())
    }

    // What is in a paragraph.

    /// Puts letters at the end of the paragraph, if there are any.
    pub(crate) fn letters(&mut self, story: &mut Story, letters: &str) -> Result<(), Error> {
        if letters.is_empty() {
            return Ok(());
        }
        self.begin(story)?;
        self.go_on(story);
        self.budget.memory(letters.len())?;
        story.open.has_text = true;
        self.dress(story);
        let style = story.style();
        let is_cut = std::mem::take(&mut story.open.is_cut);
        let Story { dress, open: Open { inlines, .. }, .. } = story;
        if let Some(Inline { props, style: last, kind: InlineKind::Text(text), .. }) = inlines.last_mut()
            && !is_cut
            && (Some(&*props), *last) == (dress.as_ref(), style)
        {
            text.push_str(letters);
            return Ok(());
        }
        let props = dress.clone().unwrap_or_default();
        self.budget.memory(size_of::<Inline>())?;
        inlines.push(Inline { props, style, ..Inline::text(letters) });
        Ok(())
    }

    /// Puts something else there.
    pub(crate) fn put(&mut self, story: &mut Story, kind: InlineKind) -> Result<(), Error> {
        self.begin(story)?;
        self.go_on(story);
        self.budget.memory(size_of::<Inline>())?;
        let props = self.dress(story).clone();
        let style = story.style();
        story.open.inlines.push(Inline { props, style, ..Inline::new(kind) });
        Ok(())
    }

    /// Puts something there that has a place in the line, as letters have.
    pub(crate) fn show(&mut self, story: &mut Story, kind: InlineKind) -> Result<(), Error> {
        // What holds here is taken over before there is anything to see.
        self.begin(story)?;
        story.open.has_text = true;
        self.put(story, kind)
    }

    /// What comes next is further down by so much, or further up.
    pub(crate) fn move_down(&mut self, by: i32, story: &mut Story) {
        let open = &mut story.open;
        let room = if open.has_text { &mut open.below } else { &mut open.above };
        *room = room.saturating_add(by);
    }

    /// Something else comes on the line of the text. If it is not as high as the first of it, there is no place for that.
    fn go_on(&mut self, story: &mut Story) {
        if story.open.below != 0 {
            self.lose(What::ParagraphFormat, How::Dropped);
        }
    }

    /// Draws a line on the line that the text is in.
    pub(crate) fn rule(&mut self, rule: Rule, story: &mut Story) {
        if story.open.rule.is_none() {
            story.open.rule = Some((rule, story.state.clone()));
        } else {
            self.lose(What::Object, How::Dropped);
        }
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
        let is_bare = story.open.is_bare();
        if let Some(state) = &mut story.open.state {
            if is_bare {
                // What codes say here still holds for the paragraph. How high its lines are goes by its first font.
                *state = State { font: state.font.clone(), ..story.state.clone() };
                story.open.style = story.paragraph_style;
            }
            return Ok(());
        }
        story.open.state = Some(story.state.clone());
        story.open.style = story.paragraph_style;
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
        let mut open = std::mem::take(&mut story.open);
        let is_rule = open.is_rule();
        // There is no text in the text above it.
        let is_alone = open.is_box && open.inlines.is_empty();
        if is_alone && (open.above, open.below) != (0, 0) {
            self.lose(What::ParagraphFormat, How::Dropped);
            (open.above, open.below) = (0, 0);
        }
        let moved = [open.above, open.below];
        if is_rule {
            self.lose(What::Object, How::Approximated);
            open.state = open.rule.as_ref().map(|rule| rule.1.clone());
        }
        let below_text = if is_rule { None } else { open.rule.take() };
        let below_text = below_text.map(|(rule, _)| rule);
        if let Some(rule) = &below_text {
            // Only one from margin to margin can be the line below a paragraph with text.
            let is_wide = matches!(rule.along, Along::All) && !open.is_box;
            self.lose(What::Object, if is_wide { How::Approximated } else { How::Dropped });
        }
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
        let (style, label) = (open.style, open.take_label());
        let mut paragraph = story::paragraph(open, &story.state, &room, default, &mut lose);
        paragraph.style = style;
        if let Some(TakenLabel { end, item }) = label {
            let rest = paragraph.inlines.split_off(end.min(paragraph.inlines.len()));
            let inlines = std::mem::replace(&mut paragraph.inlines, rest);
            paragraph.label = Some(Label { inlines, item: Some(item) });
        }
        self.budget.memory(paragraph.props.tabs.iter().flatten().count() * size_of::<TabStop>())?;
        paragraph.mark = self.dress(story).clone();
        paragraph.props.keep_with_next = is_kept.then_some(true);
        if std::mem::take(&mut story.is_last) {
            // The room below is of a hard return, and there is none.
            paragraph.props.below = Some(Length::ZERO).filter(|zero| default.below != Some(*zero));
        }
        let last = match story.blocks.last_mut() {
            Some(Block::Paragraph(last)) => Some(last),
            _ => None,
        };
        if !move_text(&mut paragraph, last, moved, default) {
            self.losses.add(What::ParagraphFormat, How::Dropped, at);
        }
        if !story.frames.is_empty() {
            // In a table that holds for its rows.
            paragraph.props.keep_together = None;
        }
        if let Some(Rule { look, along: Along::All }) = below_text {
            paragraph.props.borders.get_or_insert_default().sides.bottom = Some(look);
        }
        if is_rule
            && let Some(Block::Paragraph(last)) = story.blocks.last()
            && last.props.borders == paragraph.props.borders
            && let Some(borders) = &mut paragraph.props.borders
        {
            // Paragraphs with the same lines around them have those together.
            borders.between = borders.sides.bottom;
        }
        story.blocks.push(Block::Paragraph(paragraph));
        story.blocks.append(&mut story.after);
        self.paragraph += 1;
        Ok(())
    }

    /// Ends the paragraph if there is something in it.
    pub(crate) fn close_any(&mut self, story: &mut Story) -> Result<(), Error> {
        if story.open.is_there() {
            return self.close(story);
        }
        self.no_line(story);
        Ok(())
    }

    /// There is no paragraph here. What comes next may be further down all the same, and that goes below the last one.
    fn no_line(&mut self, story: &mut Story) {
        let by = length(std::mem::take(&mut story.open.above));
        let usual = self.document.default_paras.below;
        let is_right = match story.blocks.last_mut() {
            _ if by == Length::ZERO => true,
            Some(Block::Paragraph(last)) => move_by(&mut last.props.below, usual, by),
            _ => false,
        };
        if !is_right {
            self.lose(What::ParagraphFormat, How::Dropped);
        }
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
        self.show(story, InlineKind::Note(id))?;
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
        self.settle_numbers()?;
        self.settle_styles()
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
        if story.open.is_there()
            || story.is_new_line
            || !matches!(story.blocks.last(), Some(Block::Paragraph(_)))
        {
            story.is_last = true;
            self.close(story)?;
        }
        self.no_line(story);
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
            // There is a line too if only room is above the new column.
            let is_lower = story.blocks.is_empty() && story.open.above != 0;
            if story.has_line() || story.is_new_line || story.is_new_column || is_lower {
                self.close(story)?;
            }
            self.no_line(story);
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
        if story.has_line() || story.is_new_line || self.pages.is_fresh() {
            self.close(story)?;
        }
        self.no_line(story);
        not_with_next(story.blocks.last_mut().map(std::slice::from_mut).unwrap_or_default());
        self.pages.break_page();
        story.is_new_line = true;
        Ok(())
    }
}

/// Puts a paragraph so much further down, and what comes after it further down than that. This gives false if there is no room to go
/// up.
fn move_text(p: &mut Paragraph, last: Option<&mut Paragraph>, by: [i32; 2], default: &ParaProps) -> bool {
    let [above, mut below] = by.map(length);

    let mut is_right = true;
    if above != Length::ZERO {
        let is_break = matches!(p.inlines.first(), Some(Inline { kind: InlineKind::Break(_), .. }));
        // The room between paragraphs is that below the first, also where else it is told.
        let last = last.filter(|_| !is_break && p.props.page_break_before != Some(true));
        let (room, usual) = match last {
            Some(last) => (&mut last.props.below, default.below),
            None => (&mut p.props.above, default.above),
        };
        if !move_by(room, usual, above) {
            (is_right, below) = (false, below + above);
        }
    }
    if below != Length::ZERO {
        is_right &= move_by(&mut p.props.below, default.below, below);
    }
    is_right
}

/// Makes room so much more, if that can be.
fn move_by(room: &mut Option<Length>, usual: Option<Length>, by: Length) -> bool {
    let new = room.or(usual).unwrap_or_default() + by;
    let can_be = new >= Length::ZERO;
    if can_be {
        *room = Some(new).filter(|&new| new != usual.unwrap_or_default());
    }
    can_be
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
