//! Paragraphs, tables and fields of a text while it is read.

use std::sync::Arc;

use docmeleon_core::{Error, How, Length, What};
use docmeleon_text::{
    Alignment, Block, Border, Cell, CellJoin, CharProps, Field, FieldKind, Inline, InlineKind, Own,
    Paragraph, Row, RowHeight, Sides, StyleId, Table, VerticalAlign,
};

use docmeleon_packing::charset;

use super::properties::{Chars, Fonts};
use super::{Dest, Reader};
use crate::NAME;
use crate::kept::{NAMED, TYPED};
use crate::symbol::Symbol;

/// A text while it is read: the main text, a header, a note, or what is in a text box.
#[derive(Default)]
pub(super) struct Story {
    pub(super) blocks: Vec<Block>,
    /// The tables that are open, each in a cell of the one before.
    levels: Vec<Level>,
    /// What is in the paragraph so far.
    pieces: Vec<Piece>,
    /// The fields that are open.
    pub(super) frames: Vec<Frame>,
    /// What comes after the paragraph: the text of boxes that hang on it.
    pub(super) after: Vec<Block>,
    /// The looks of a `\chftn` that a note may follow.
    pub(super) reference: Option<Chars>,
    /// What is said of the rows of tables, and of those in cells.
    pub(super) row: RowProps,
    pub(super) nested_row: RowProps,
    /// There was a `\pard` since the last row.
    pub(super) has_pard: bool,
}

/// An open table.
#[derive(Default)]
struct Level {
    rows: Vec<Row>,
    /// The cells of the row that have ended, and what is in the one that has not.
    cells: Vec<Vec<Block>>,
    current: Vec<Block>,
}

/// Something in a paragraph, with its looks as the file says them.
struct Piece {
    chars: Chars,
    kind: PieceKind,
}

enum PieceKind {
    Inline(InlineKind),
    Field(FieldKind, Vec<Piece>),
}

/// An open field.
#[derive(Default)]
pub(super) struct Frame {
    pub(super) instruction: String,
    /// How the instruction looks: programs show a result so that is not in the file.
    pub(super) looks: Option<Chars>,
    /// What the paragraph had before the field's result.
    outer: Option<Vec<Piece>>,
    result: Vec<Piece>,
    /// The result goes beyond a paragraph, and stands in the text without the field.
    is_broken: bool,
}

/// What a file says of a row.
#[derive(Clone, Default)]
pub(super) struct RowProps {
    pub(super) cells: Vec<CellProps>,
    /// The next cell.
    pub(super) cell: CellProps,
    pub(super) alignment: Alignment,
    pub(super) left: Length,
    pub(super) height: RowHeight,
    /// Half the room between cells, which is how Word 97 says the padding.
    pub(super) gap: Length,
    pub(super) padding: Length,
    pub(super) has_padding: bool,
    pub(super) heading: bool,
    pub(super) keep_together: bool,
    /// It has lines of its own, which hold for cells without any.
    pub(super) has_borders: bool,
    /// The table has a place of its own, with the text around it.
    pub(super) has_place: bool,
}

/// What a file says of a cell.
#[derive(Clone, Default)]
pub(super) struct CellProps {
    pub(super) right: Length,
    /// It is one with the cell at its left.
    pub(super) goes_on: bool,
    pub(super) join: CellJoin,
    pub(super) borders: Sides<Option<Border>>,
    pub(super) fill: docmeleon_core::Color,
    pub(super) align: VerticalAlign,
}

impl Story {
    /// Whether the paragraph has anything in it.
    pub(super) fn has_text(&self) -> bool {
        !self.pieces.is_empty() || self.reference.is_some() || !self.after.is_empty()
    }

    /// Whether no paragraph or table has ended or begun.
    pub(super) fn is_empty(&self) -> bool {
        self.blocks.is_empty() && self.levels.is_empty()
    }

    /// Whether a row has begun and not ended.
    fn is_in_row(&self) -> bool {
        self.levels.first().is_some_and(|level| !level.cells.is_empty() || !level.current.is_empty())
    }

    /// Whether the last thing in it was the end of a row, and no paragraph has begun since.
    pub(super) fn has_just_ended_table(&self) -> bool {
        !self.levels.is_empty() && !self.is_in_row() && !self.has_text() && !self.has_pard
    }

    /// Where the next block goes.
    fn target(&mut self) -> &mut Vec<Block> {
        match self.levels.last_mut() {
            Some(level) => &mut level.current,
            None => &mut self.blocks,
        }
    }

    /// Adds text to the paragraph. How much memory it takes.
    pub(super) fn put_text(&mut self, text: &str, chars: &Chars) -> usize {
        if let Some(Piece { chars: last, kind: PieceKind::Inline(InlineKind::Text(own)) }) =
            self.pieces.last_mut()
            && last == chars
        {
            own.push_str(text);
            return text.len();
        }
        self.put(InlineKind::Text(text.to_owned()), chars.clone()) + text.len()
    }

    /// Takes a number that is typed before the note that was put last, and at the start of what is in that note, for
    /// numbers that the program gives. Whether both are there.
    pub(super) fn take_number(&mut self, number: &str, note: &mut [Block]) -> bool {
        let is_digit = |c: Option<char>| c.is_some_and(|c| c.is_ascii_digit());
        let [.., Piece { kind: PieceKind::Inline(InlineKind::Text(before)), chars }, mark] =
            &mut self.pieces[..]
        else {
            return false;
        };
        let Some(Block::Paragraph(Paragraph { inlines, .. })) = note.first_mut() else { return false };
        // Some have a tab or spaces before it.
        let is_empty = |inline: &Inline| match &inline.kind {
            InlineKind::Tab => true,
            InlineKind::Text(text) => text.trim().is_empty(),
            _ => false,
        };
        let Some(at) = inlines.iter().position(|inline| !is_empty(inline)) else { return false };
        let InlineKind::Text(text) = &inlines[at].kind else { return false };
        let (spaces, text) = text.split_at(text.len() - text.trim_start().len());
        let (Some(start), Some(rest)) = (before.strip_suffix(number), text.strip_prefix(number)) else {
            return false;
        };
        if is_digit(start.chars().next_back()) || is_digit(rest.chars().next()) {
            return false;
        }
        let parts =
            [InlineKind::Text(spaces.to_owned()), InlineKind::NoteNumber, InlineKind::Text(rest.to_owned())];
        mark.chars = chars.clone();
        before.truncate(start.len());
        if before.is_empty() {
            self.pieces.remove(self.pieces.len() - 2);
        }
        let whole = inlines.remove(at);
        let has_text = |kind: &InlineKind| !matches!(kind, InlineKind::Text(text) if text.is_empty());
        let parts = parts.into_iter().filter(has_text).map(|kind| Inline { kind, ..whole.clone() });
        inlines.splice(at..at, parts);
        true
    }

    /// Adds something else to it.
    pub(super) fn put(&mut self, kind: InlineKind, chars: Chars) -> usize {
        self.pieces.push(Piece { chars, kind: PieceKind::Inline(kind) });
        // As it is now, and as it will be in the document.
        size_of::<Piece>() + size_of::<Inline>()
    }

    /// Lets the text that the open fields have so far stand by itself. How many there were.
    fn break_fields(&mut self) -> usize {
        let mut broken = 0;
        let mut pieces = Vec::new();
        for frame in &mut self.frames {
            if let Some(outer) = frame.outer.take() {
                pieces.extend(outer);
                frame.is_broken = true;
                broken += 1;
            }
        }
        if broken > 0 {
            pieces.append(&mut self.pieces);
            self.pieces = pieces;
        }
        broken
    }
}

/// What a field shows, by its instruction.
fn kind_of(instruction: &str) -> FieldKind {
    let instruction = instruction.trim();
    let (name, rest) = instruction.split_once(char::is_whitespace).unwrap_or((instruction, ""));
    // This says that a new result looks like the old one.
    let rest = rest.replace("\\* MERGEFORMAT", "");
    let rest = rest.trim();
    let is = |own: &str| name.eq_ignore_ascii_case(own);
    let quoted = |text: &str| text.strip_prefix('"').and_then(|t| t.strip_suffix('"')).map(str::to_owned);
    if is("HYPERLINK") {
        let anchor = rest.strip_prefix("\\l ").and_then(|rest| quoted(rest.trim()));
        let anchor = anchor.filter(|to| !to.contains('"')).map(|to| format!("#{to}"));
        if let Some(to) =
            anchor.or_else(|| quoted(rest).filter(|to| !to.contains('"') && !to.starts_with('#')))
        {
            return FieldKind::Link(to);
        }
    }
    match () {
        () if !rest.is_empty() => {}
        () if is("PAGE") => return FieldKind::PageNumber,
        () if is("NUMPAGES") => return FieldKind::PageCount,
        () if is("SECTION") => return FieldKind::SectionNumber,
        () if is("DATE") => return FieldKind::Date,
        () if is("TIME") => return FieldKind::Time,
        () => {}
    }
    FieldKind::Word(instruction.to_owned())
}

impl Reader {
    // Fields.

    pub(super) fn start_result(&mut self) {
        let story = self.story();
        if let Some(frame) = story.frames.last_mut().filter(|frame| frame.outer.is_none() && !frame.is_broken)
        {
            frame.outer = Some(std::mem::take(&mut story.pieces));
        }
    }

    pub(super) fn end_result(&mut self) {
        let story = self.story();
        if let Some(frame) = story.frames.last_mut()
            && let Some(outer) = frame.outer.take()
        {
            frame.result.append(&mut story.pieces);
            story.pieces = outer;
        }
    }

    pub(super) fn end_field(&mut self) -> Result<(), Error> {
        // A `\chftn` at its end stands in its result.
        let Some(mut frame) = self.story().frames.pop() else { return Ok(()) };
        if frame.is_broken {
            self.lose(What::Field, How::Replaced);
            return Ok(());
        }
        self.settle_reference()?;
        self.budget.memory(size_of::<Piece>() + size_of::<Inline>())?;
        let looks = frame.looks.filter(|_| frame.result.is_empty());
        let chars = looks.unwrap_or_else(|| self.chars_of(""));
        // It was taken out with the text around it.
        if chars.is_deleted && frame.result.is_empty() {
            self.lose(What::Revision, How::Dropped);
            return Ok(());
        }
        // Word gives these no result, and shows the character.
        if frame.result.is_empty()
            && let Some(symbol) = Symbol::of(&frame.instruction)
        {
            let outer = std::mem::take(&mut self.story().pieces);
            self.put_symbol(symbol, chars.clone())?;
            frame.result = std::mem::replace(&mut self.story().pieces, outer);
        }
        let kind = PieceKind::Field(kind_of(&frame.instruction), frame.result);
        self.story().pieces.push(Piece { chars, kind });
        Ok(())
    }

    /// Puts the character of a `SYMBOL` field in the text. The state is that of the field's group, which ends.
    fn put_symbol(&mut self, symbol: Symbol, looks: Chars) -> Result<(), Error> {
        (self.state.fonts, self.state.chars) = (Fonts::default(), looks);
        if let Some(name) = &symbol.font {
            self.budget.work(self.fonts.len())?;
            let named = self.fonts.iter().filter(|(_, font)| font.name.eq_ignore_ascii_case(name));
            // It may be there twice, for letters and for signs.
            match named.map(|(&number, font)| (!font.has_signs, number)).min().map(|(_, number)| number) {
                Some(number) => {
                    self.state.chars.font = Some(number);
                    self.state.chars.props.font = self.font_name(number);
                }
                None => self.lose(What::Font, How::Dropped),
            }
        }
        if symbol.size.is_some() {
            self.state.chars.props.size = symbol.size;
        }
        if symbol.is_unicode {
            let c = char::from_u32(symbol.code).filter(|c| !c.is_control());
            if c.is_none() {
                self.lose(What::Character, How::Replaced);
            }
            return self.put_text(c.unwrap_or(charset::UNKNOWN).encode_utf8(&mut [0; 4]));
        }
        self.state.dest = Dest::Text;
        self.bytes.push(symbol.code as u8);
        self.flush()
    }

    // Paragraphs.

    /// Ends the paragraph, in as many tables as it says itself or as `depth` says.
    pub(super) fn end_paragraph(&mut self, depth: Option<usize>) -> Result<(), Error> {
        self.half = None;
        self.settle_reference()?;
        self.settle_styles()?;
        self.story().break_fields();
        let depth = match depth {
            Some(depth) => depth,
            None if self.state.para.in_table => self.state.para.nesting.max(1),
            None => usize::from(self.story().is_in_row()),
        };
        self.enter(depth)?;
        let pieces = std::mem::take(&mut self.story().pieces);
        let paragraph = self.paragraph(pieces)?;
        let story = self.story();
        let after = std::mem::take(&mut story.after);
        let target = story.target();
        target.push(Block::Paragraph(paragraph));
        target.extend(after);
        Ok(())
    }

    fn paragraph(&mut self, pieces: Vec<Piece>) -> Result<Paragraph, Error> {
        let number = self.state.para.style;
        let style = self.style_of(number, false);
        let own = self.state.para.props();
        let mut kept = self.state.para.own(self.options.has_hyphens());
        let flat = self.flat.as_ref().expect("made before the first paragraph");
        let is_unsaid = |own: &&Own| own.key != NAMED && !self.state.para.says(own.key);
        kept.extend(flat.inherited(style).iter().filter(is_unsaid).cloned());
        let size = size_of_val(&kept[..]) + kept.iter().map(|own| own.data.len()).sum::<usize>();
        self.budget
            .memory(size_of::<Block>() + size_of_val(own.tabs.as_deref().unwrap_or_default()) + size)?;
        let mark = self.chars_of("").props;
        let flat = self.flat.as_ref().expect("made before the first paragraph");
        let (below, unsaid) = flat.paras(style);
        // They were copied, for every paragraph again.
        self.budget.work(2 * below.tabs.as_ref().map_or(0, Vec::len))?;
        let props = own.beyond(&below, &unsaid);
        let (below, unsaid) = flat.chars(None, style);
        let mark = mark.beyond(&below, &unsaid);
        let inlines = self.inlines(pieces, style, &(below, unsaid));
        Ok(Paragraph { style, props, label: None, inlines, mark, own: kept })
    }

    /// What of these pieces is not said by the paragraph's style, in which characters stand as `plain` says.
    fn inlines(
        &mut self,
        pieces: Vec<Piece>,
        paragraph: Option<StyleId>,
        plain: &(CharProps, CharProps),
    ) -> Vec<Inline> {
        let mut inlines: Vec<Inline> = Vec::with_capacity(pieces.len());
        for piece in pieces {
            let style = piece.chars.style.and_then(|n| self.style_of(Some(n), true));
            let flat = self.flat.as_ref().expect("made before the first paragraph");
            let own = style.map(|_| flat.chars(style, paragraph));
            let (below, unsaid) = own.as_ref().unwrap_or(plain);
            let props = piece.chars.props.beyond(below, unsaid);
            let kind = match piece.kind {
                PieceKind::Inline(kind) => kind,
                // Fields are no deeper in each other than groups may be.
                PieceKind::Field(kind, result) => {
                    InlineKind::Field(Field { kind, result: self.inlines(result, paragraph, plain) })
                }
            };
            let is_typed =
                matches!(kind, InlineKind::Note(id) if self.typed_marks.binary_search(&id).is_ok());
            // Pieces that said it in other ways may look the same after all.
            if let InlineKind::Text(text) = &kind
                && let Some(Inline { style: s, props: p, kind: InlineKind::Text(last), .. }) =
                    inlines.last_mut()
                && (*s, &*p) == (style, &props)
            {
                last.push_str(text);
                continue;
            }
            let typed = is_typed.then(|| Own { format: NAME, key: TYPED, data: Arc::default() });
            inlines.push(Inline { style, props, kind, own: typed.into_iter().collect() });
        }
        inlines
    }

    // Tables.

    /// Ends the tables that are deeper than this, and begins those that are not there yet.
    pub(super) fn enter(&mut self, depth: usize) -> Result<(), Error> {
        self.budget.depth(depth)?;
        while self.story().levels.len() > depth {
            let is_unfinished =
                self.story().levels.last().is_some_and(|l| !l.cells.is_empty() || !l.current.is_empty());
            if is_unfinished {
                self.lose(What::Damage, How::Approximated);
                self.end_row_at_last()?;
            }
            let story = self.story();
            let level = story.levels.pop().unwrap_or_default();
            if !level.rows.is_empty() {
                story.target().push(Block::Table(Table { rows: level.rows }));
            }
        }
        while self.story().levels.len() < depth {
            self.budget.memory(size_of::<Level>())?;
            self.story().levels.push(Level::default());
        }
        Ok(())
    }

    /// Ends a cell of the table that is so deep.
    pub(super) fn end_cell(&mut self, depth: usize) -> Result<(), Error> {
        self.end_paragraph(Some(depth))?;
        self.budget.memory(size_of::<Cell>())?;
        if let Some(level) = self.story().levels.last_mut() {
            let cell = std::mem::take(&mut level.current);
            level.cells.push(cell);
        }
        Ok(())
    }

    /// Ends a row of it.
    pub(super) fn end_row(&mut self, depth: usize) -> Result<(), Error> {
        if self.story().has_text() {
            self.lose(What::Damage, How::Approximated);
            self.end_cell(depth)?;
        }
        self.enter(depth)?;
        self.end_row_at_last()
    }

    /// Ends the row of the innermost table.
    fn end_row_at_last(&mut self) -> Result<(), Error> {
        let story = self.story();
        let is_nested = story.levels.len() > 1;
        story.has_pard = false;
        let Some(level) = story.levels.last_mut() else { return Ok(()) };
        let mut texts = std::mem::take(&mut level.cells);
        if !level.current.is_empty() {
            texts.push(std::mem::take(&mut level.current));
        }
        let props = if is_nested { story.nested_row.clone() } else { story.row.clone() };
        let count = props.cells.len().max(texts.len());
        // A cell that is not there gets an empty paragraph.
        self.budget.memory(count * (size_of::<Cell>() + size_of::<Block>()) + size_of::<Row>())?;
        self.budget.work(count)?;
        if count == 0 || props.cells.len() != texts.len() {
            self.lose(What::Damage, How::Approximated);
        }
        if count == 0 {
            return Ok(());
        }
        if props.has_borders && props.cells.iter().all(|cell| cell.borders == Sides::default()) {
            self.lose(What::Table, How::Approximated);
        }
        if props.has_place {
            self.lose(What::Table, How::Dropped);
        }
        let mut cells: Vec<Cell> = Vec::with_capacity(count);
        let (mut left, mut texts) = (props.left, texts.into_iter());
        for i in 0..count {
            let blocks = texts.next().unwrap_or_else(|| vec![Block::Paragraph(Paragraph::default())]);
            let own =
                props.cells.get(i).cloned().unwrap_or(CellProps { right: left, ..CellProps::default() });
            let width = (own.right - left).max(Length::ZERO);
            left = left.max(own.right);
            match cells.last_mut().filter(|_| own.goes_on) {
                Some(cell) => {
                    cell.width = cell.width + width;
                    cell.borders.right = own.borders.right;
                    let is_blank = |b: &Block| matches!(b, Block::Paragraph(p) if p.inlines.is_empty());
                    if !blocks.iter().all(is_blank) {
                        cell.blocks.extend(blocks);
                    }
                }
                None => cells.push(Cell {
                    width,
                    join: own.join,
                    borders: own.borders,
                    fill: own.fill,
                    align: own.align,
                    blocks,
                }),
            }
        }
        let row = Row {
            cells,
            alignment: props.alignment,
            left: props.left,
            height: props.height,
            padding: if props.has_padding { props.padding } else { props.gap },
            heading: props.heading,
            keep_together: props.keep_together,
        };
        if let Some(level) = self.story().levels.last_mut() {
            level.rows.push(row);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fields_by_their_instruction() {
        for (instruction, kind) in [
            (" PAGE ", FieldKind::PageNumber),
            ("page  \\* MERGEFORMAT", FieldKind::PageNumber),
            ("NUMPAGES", FieldKind::PageCount),
            ("HYPERLINK \"http://a.b/c?d\"", FieldKind::Link("http://a.b/c?d".into())),
            ("HYPERLINK \\l \"here\"", FieldKind::Link("#here".into())),
            ("DATE \\@ \"d MMM\"", FieldKind::Word("DATE \\@ \"d MMM\"".into())),
            ("HYPERLINK \"a\" \\o \"b\"", FieldKind::Word("HYPERLINK \"a\" \\o \"b\"".into())),
            ("", FieldKind::Word(String::new())),
        ] {
            assert_eq!(kind_of(instruction), kind, "{instruction}");
        }
    }
}
