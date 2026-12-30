//! The text in frames, put together again from the lines that the program had broken it into.

use std::sync::Arc;

use docmeleon_core::{Error, How, Length, What};
use docmeleon_text::{
    Block, Bookmark, Break, CharProps, Field, FieldKind, Inline, InlineKind, Label, ParaProps, Paragraph,
    StyleId, StyleKind, Table,
};

use crate::file::{UNICODE, number};
use crate::looks::{Letters, Looks, State, paras, stops};
use crate::objects::{Kind, Line};
use crate::read::Reader;
use crate::tables::{self, Above};
use crate::tokens::{Token, Tokens, code, name, set};

/// The bits of a line. The lowest three say how it ends.
const END: u16 = 7;
const STARTS_PARAGRAPH: u16 = 0x80;
/// Lines beside an object, some of which have no text.
const BESIDE: u16 = 0x300;
/// How a line can end: with a space that is not there, without one, with the paragraph going on in the next line, and before the end
/// of the page. All others end a paragraph.
const AT_SPACE: u16 = 1;
const WITHIN_WORD: u16 = 2;
const AT_BREAK: u16 = 3;
const LINE_BREAK: u16 = 4;
const PAGE_BREAK: u16 = 7;

/// A paragraph or a table, and where it stands.
pub(crate) struct Placed {
    pub(crate) block: Block,
    /// The pages that it begins and ends on.
    pub(crate) start: usize,
    pub(crate) end: usize,
    /// What follows it is on a new page or in a new column.
    pub(crate) then: Option<Break>,
    /// The id of the note that it belongs to, in a frame with notes.
    pub(crate) note: Option<u32>,
}

/// A paragraph that is being read.
#[derive(Default)]
struct Open<'a> {
    paragraph: Paragraph,
    start: usize,
    /// The letters that look like the last one, and how that is.
    letters: String,
    look: Letters,
    /// A link that has begun: where it leads, and what it shows.
    link: Option<(String, Vec<Inline>)>,
    /// The end of a bookmark is still to come.
    bookmark: Option<Arc<str>>,
    /// Its label is the number of a heading of this level.
    level: u8,
    /// It is a row of a table.
    row: Option<(usize, &'a [u8])>,
    /// What is anchored in it and comes behind it.
    behind: Vec<Block>,
}

/// Where in a text we are.
#[derive(Default)]
struct Flow<'a> {
    state: State<'a>,
    open: Option<Open<'a>>,
    out: Vec<Placed>,
    page: usize,
    note: Option<u32>,
    /// The last line ended its page, and maybe the paragraph goes on.
    pending: Option<Break>,
    above: Above,
}

/// How letters look beyond their styles, and the one that they have for themselves.
pub(crate) type Look = (CharProps, Option<StyleId>);

impl<'a> Reader<'a> {
    /// Reads the text that goes through some frames.
    pub(crate) fn text(&mut self, frames: &[usize]) -> Result<Vec<Placed>, Error> {
        let objects = self.objects;
        let mut flow = Flow::default();
        for (at, &index) in frames.iter().enumerate() {
            let frame = &objects.all[index];
            self.is_shown[index] = true;
            if at > 0 && !frame.goes_on && frame.kind != Kind::Body {
                self.end(&mut flow)?;
                flow.state = State::default();
            }
            // The next frame may be on the same page.
            let next = frames.get(at + 1).map(|&next| objects.all[next].page);
            flow.page = frame.page;
            for line in &objects.lines[frame.lines.clone()] {
                self.line(line, &mut flow, next == Some(frame.page))?;
            }
        }
        self.end(&mut flow)?;
        Ok(flow.out)
    }

    fn line(&mut self, line: &Line<'a>, flow: &mut Flow<'a>, has_column: bool) -> Result<(), Error> {
        let is_old = self.blocks.version < UNICODE;
        self.budget.work(line.tokens.len() + 1)?;
        let tokens = Tokens::new(line.tokens, is_old);
        if line.bits & BESIDE != 0 && !tokens.clone().any(is_shown) {
            // The room beside an object. What it says of looks holds for the lines behind it.
            tokens.for_each(|token| {
                flow.state.take(token);
            });
            return Ok(());
        }
        let is_new = line.bits & STARTS_PARAGRAPH != 0;
        if is_new && flow.open.is_some() {
            self.end(flow)?;
        }
        let then = flow.pending.take();
        if flow.open.is_none() {
            self.budget.memory(size_of::<Paragraph>() + size_of::<Placed>())?;
            flow.open = Some(Open { start: flow.page, ..Open::default() });
        } else if let Some(then) = then {
            self.put(flow, InlineKind::Break(then))?;
        }
        for token in tokens {
            self.token(token, line, flow)?;
        }
        match line.bits & END {
            // A row is a paragraph of its own, however it ends.
            LINE_BREAK if flow.open.as_ref().is_some_and(|open| open.row.is_some()) => self.end(flow)?,
            AT_SPACE => self.letter(' ', flow)?,
            WITHIN_WORD | AT_BREAK => {}
            LINE_BREAK => self.put(flow, InlineKind::LineBreak)?,
            // Whether the paragraph goes on is only seen at the next line.
            PAGE_BREAK => flow.pending = Some(if has_column { Break::Column } else { Break::Page }),
            _ => self.end(flow)?,
        }
        Ok(())
    }

    fn token(&mut self, token: Token<'a>, line: &Line<'a>, flow: &mut Flow<'a>) -> Result<(), Error> {
        let (order, place) = (self.blocks.order, line.place);
        let is_old = self.blocks.version < UNICODE;
        match token {
            Token::Letter(letter) => self.letter(letter, flow)?,
            Token::Tab => self.put(flow, InlineKind::Tab)?,
            Token::Unknown => self.lose(What::Character, How::Dropped, place),
            Token::Broken => self.lose(What::Damage, How::Dropped, place),
            Token::Set(set::LINK, 0) => self.end_link(flow)?,
            // What a formula comes to is text, and which one it was is said before it. The others are for the program.
            Token::Set(set::LINK | set::FORMULA, _) => {}
            Token::Bytes(code::ANCHOR, data) => self.anchor(order.long(data, 0), line, flow)?,
            Token::Bytes(code::ROW, data) => {
                if let Some(open) = &mut flow.open {
                    open.row = Some((place, data));
                }
            }
            Token::Bytes(code::LABEL, data) => self.label(data, flow)?,
            Token::Bytes(code::PAGE_NUMBER, _) => self.field(flow, FieldKind::PageNumber)?,
            Token::Bytes(code::PAGE_COUNT, _) => self.field(flow, FieldKind::PageCount)?,
            Token::Bytes(code::DATE, data) => {
                // Some are so many days later.
                if data.get(2..).is_some_and(|days| days.iter().any(|&byte| byte != 0)) {
                    self.lose(What::Field, How::Approximated, place);
                }
                self.field(flow, FieldKind::Date)?;
            }
            Token::Bytes(code::FILE_NAME, _) => self.field(flow, FieldKind::Word("FILENAME".into()))?,
            Token::Bytes(code::MERGE, data) => {
                let field = names(data, 4, is_old).next().unwrap_or_default();
                self.lose(What::Field, How::Approximated, place);
                self.budget.memory(8 * field.len())?;
                self.flush(flow)?;
                let mut shown = Inline::text(format!("«{}»", field.replace('\n', " ")));
                shown.props = self.look(&flow.state)?.0;
                // Between quotes nothing may stand that ends them.
                let kind = FieldKind::Word(format!("MERGEFIELD \"{}\"", unquoted(&field)));
                self.put(flow, InlineKind::Field(Field { kind, result: vec![shown] }))?;
            }
            Token::Bytes(code::INDEX, data) => {
                // The entry, and the one that it stands under.
                let mut names = names(data, 2, is_old);
                let (entry, under) = (names.next().unwrap_or_default(), names.next().unwrap_or_default());
                let words: Vec<String> = [under, entry]
                    .iter()
                    .filter(|name| !name.is_empty())
                    .map(|name| unquoted(name))
                    .collect();
                if !words.is_empty() {
                    self.budget.memory(4 * data.len())?;
                    self.field(flow, FieldKind::Word(format!("XE \"{}\"", words.join(":"))))?;
                }
            }
            Token::Bytes(code::LINK, data) => {
                self.end_link(flow)?;
                self.flush(flow)?;
                let mut names = names(data, 4, is_old);
                let (file, target) = (names.next().unwrap_or_default(), names.next().unwrap_or_default());
                self.budget.memory(4 * data.len())?;
                let link = if target.is_empty() { file } else { format!("{file}#{target}") };
                if let Some(open) = flow.open.as_mut().filter(|_| !link.is_empty()) {
                    open.link = Some((link, Vec::new()));
                }
            }
            Token::Bytes(code::TARGET, data) => {
                self.end_link(flow)?;
                let name: Arc<str> = names(data, 4, is_old).next().unwrap_or_default().into();
                self.budget.memory(4 * name.len() + 64)?;
                // Two with the same name would be one.
                if name.is_empty() || !self.bookmarks.insert(name.clone()) {
                    self.lose(What::Bookmark, How::Dropped, place);
                } else {
                    self.put(flow, InlineKind::Bookmark(Bookmark::Start(name.clone())))?;
                    if let Some(open) = &mut flow.open {
                        open.bookmark = Some(name);
                    }
                }
            }
            Token::Bytes(code::NOTE, data) => {
                let id = order.long(data, 0);
                match self.notes.remove(&id) {
                    Some(note) => {
                        self.numbers.push((flow.page, order.long(data, 4)));
                        self.put(flow, InlineKind::Note(note))?;
                    }
                    None => self.lose(What::Note, How::Dropped, place),
                }
            }
            Token::Bytes(code::NOTE_TEXT, data) => {
                let id = order.long(data, 0);
                if flow.open.as_ref().is_some_and(|open| open.is_blank()) {
                    flow.note = Some(id);
                }
                self.put(flow, InlineKind::NoteNumber)?;
            }
            Token::Bytes(code::FORMULA, _) => self.lose(What::Field, How::Replaced, place),
            Token::Bytes(code::COMMENT, data) => {
                if !data.is_empty() {
                    self.lose(What::Comment, How::Dropped, place);
                }
            }
            Token::Bytes(code::DELETED, _) => self.lose(What::Revision, How::Dropped, place),
            // Text for a page of the web.
            Token::Bytes(code::HTML, _) => self.lose(What::Own, How::Dropped, place),
            Token::Bytes(code::TABS, tabs) => {
                if stops(tabs, is_old).1 {
                    self.lose(What::Damage, How::Dropped, place);
                }
                flow.state.take(token);
            }
            Token::Bytes(..) => self.lose(What::Unknown, How::Dropped, place),
            Token::Set(..) | Token::Number(..) => {
                flow.state.take(token);
                if matches!(token, Token::Set(..) | Token::Number(code::HIGHLIGHT, _))
                    && Looks::has_more(&flow.state.letters)
                {
                    self.lose(What::CharacterFormat, How::Dropped, place);
                }
            }
        }
        Ok(())
    }

    /// Something that stands on the page, anchored here.
    fn anchor(&mut self, id: u32, line: &Line<'a>, flow: &mut Flow<'a>) -> Result<(), Error> {
        let Some(index) = self.find(id) else { return Ok(()) };
        let objects = self.objects;
        let object = &objects.all[index];
        if object.kind == Kind::Picture {
            let Some(placed) = self.picture(object)? else { return Ok(()) };
            // It stands in the line if that is high enough for it.
            let height = crate::file::length(line.height) + Length::points(1);
            if object.bottom - object.top > height {
                self.lose(What::Object, How::Approximated, object.place);
            }
            return self.put(flow, InlineKind::Picture(placed));
        }
        let blocks = self.object(index)?;
        if let Some(open) = &mut flow.open {
            open.behind.extend(blocks);
        }
        Ok(())
    }

    /// The number or the sign of a paragraph in a list, as it was shown.
    fn label(&mut self, data: &[u8], flow: &mut Flow<'a>) -> Result<(), Error> {
        let is_old = self.blocks.version < UNICODE;
        // Four bytes, a bit for the level of a heading or of a list, and how the label looks beyond its paragraph. That is of any length,
        // and ends with a 0 as well.
        let mut at = 4;
        let bits = number(data, &mut at).unwrap_or(0);
        let has_looks = number(data, &mut at).unwrap_or(0) != 0;
        if has_looks {
            at = data.iter().rposition(|&byte| byte == 0).map_or(at, |last| at.max(last + 1));
        }
        let start = flow.open.as_ref().is_some_and(|open| open.is_blank());
        self.flush(flow)?;
        let mut inlines = std::mem::take(match &mut flow.open {
            Some(open) => &mut open.paragraph.inlines,
            None => return Ok(()),
        });
        for token in Tokens::new(data.get(at..).unwrap_or_default(), is_old) {
            match token {
                Token::Letter(letter) => self.letter(letter, flow)?,
                Token::Tab => self.put(flow, InlineKind::Tab)?,
                _ => {}
            }
        }
        self.flush(flow)?;
        if let Some(open) = &mut flow.open {
            let label = std::mem::take(&mut open.paragraph.inlines);
            if start && !label.is_empty() {
                open.paragraph.label = Some(Label { inlines: label, item: None });
                open.level = level(bits);
            } else {
                inlines.extend(label);
            }
            open.paragraph.inlines = inlines;
        }
        Ok(())
    }

    /// How letters look beyond their styles.
    fn look(&mut self, state: &State<'_>) -> Result<Look, Error> {
        let key = (state.letters, state.shape.style);
        if let Some(look) = self.known.get(&key) {
            return Ok(look.clone());
        }
        self.budget.memory(size_of::<Look>() + size_of_val(&key))?;
        let own = self.looks.letters(&state.letters, &mut self.budget)?;
        let paragraph = self.styles.id(state.shape.style, StyleKind::Paragraph);
        let style = self.styles.id(state.letters.style, StyleKind::Character);
        let below = self.styles.letters(style).over(&self.styles.letters(paragraph)).over(&self.usual.0);
        let look = (own.without(&below), style);
        self.known.insert(key, look.clone());
        Ok(look)
    }

    fn letter(&mut self, letter: char, flow: &mut Flow<'a>) -> Result<(), Error> {
        let look = flow.state.letters;
        if flow.open.as_ref().is_some_and(|open| open.look != look && !open.letters.is_empty()) {
            self.flush(flow)?;
        }
        let Some(open) = &mut flow.open else { return Ok(()) };
        self.budget.memory(letter.len_utf8())?;
        open.look = look;
        open.letters.push(letter);
        Ok(())
    }

    /// Ends the letters that look alike.
    fn flush(&mut self, flow: &mut Flow<'a>) -> Result<(), Error> {
        let Some(open) = flow.open.as_mut().filter(|open| !open.letters.is_empty()) else { return Ok(()) };
        let (letters, look) = (std::mem::take(&mut open.letters), open.look);
        self.budget.memory(size_of::<Inline>())?;
        let shape = flow.state.shape.clone();
        let (props, style) = self.look(&State { letters: look, shape })?;
        let inline = Inline { props, style, ..Inline::text(letters) };
        if let Some(open) = &mut flow.open {
            open.push(inline);
        }
        Ok(())
    }

    /// Puts something that is no letter into the paragraph.
    fn put(&mut self, flow: &mut Flow<'a>, kind: InlineKind) -> Result<(), Error> {
        self.flush(flow)?;
        self.budget.memory(size_of::<Inline>())?;
        let (props, style) = self.look(&flow.state)?;
        if let Some(open) = &mut flow.open {
            open.push(Inline { props, style, ..Inline::new(kind) });
        }
        Ok(())
    }

    fn field(&mut self, flow: &mut Flow<'a>, kind: FieldKind) -> Result<(), Error> {
        self.put(flow, InlineKind::Field(Field { kind, result: Vec::new() }))
    }

    /// Ends a link and a bookmark, if there are any.
    fn end_link(&mut self, flow: &mut Flow<'a>) -> Result<(), Error> {
        let Some(open) = flow.open.as_mut().filter(|open| open.link.is_some() || open.bookmark.is_some())
        else {
            return Ok(());
        };
        let bookmark = open.bookmark.take();
        self.flush(flow)?;
        let link = flow.open.as_mut().and_then(|open| open.link.take());
        if let Some((link, result)) = link.filter(|(_, result)| !result.is_empty()) {
            self.put(flow, InlineKind::Field(Field { kind: FieldKind::Link(link), result }))?;
        }
        if let Some(name) = bookmark {
            self.put(flow, InlineKind::Bookmark(Bookmark::End(name)))?;
        }
        Ok(())
    }

    /// Ends a paragraph.
    fn end(&mut self, flow: &mut Flow<'a>) -> Result<(), Error> {
        self.end_link(flow)?;
        self.flush(flow)?;
        let then = flow.pending.take();
        let Some(open) = flow.open.take() else { return Ok(()) };
        let Open { mut paragraph, start, level, row, behind, .. } = open;
        let mut put = |block: Block, then: Option<Break>| {
            flow.out.push(Placed { block, start, end: flow.page, then, note: flow.note });
        };
        let has_text = !paragraph.is_empty();
        if row.is_none() || has_text {
            let shape = &flow.state.shape;
            let style = self.styles.id(shape.style, StyleKind::Paragraph);
            let own = paras(shape, self.blocks.version < UNICODE, &mut self.budget)?;
            let below = self.styles.paras(style).over(&self.usual.1);
            let level = Some(level).filter(|&level| level > 0 && below.outline_level != Some(level));
            paragraph.style = style;
            paragraph.props = ParaProps { outline_level: level, ..own.without(&below) };
            paragraph.mark = self.look(&flow.state)?.0;
            put(Block::Paragraph(paragraph), None);
        }
        if let Some((place, data)) = row {
            let is_first = tables::number(self.blocks, data) == 0;
            let last = flow.out.last_mut().filter(|_| !is_first && !has_text);
            let is_more = last
                .as_ref()
                .is_some_and(|last| matches!(last.block, Block::Table(_)) && last.then.is_none());
            if !is_more {
                flow.above.clear();
            }
            let row = self.row(data, place, &mut flow.above)?;
            match flow.out.last_mut().filter(|_| is_more) {
                Some(Placed { block: Block::Table(table), end, .. }) => {
                    table.rows.push(row);
                    *end = flow.page;
                }
                _ => flow.out.push(Placed {
                    block: Block::Table(Table { rows: vec![row] }),
                    start,
                    end: flow.page,
                    then: None,
                    note: flow.note,
                }),
            }
        }
        for block in behind {
            flow.out.push(Placed { block, start, end: flow.page, then: None, note: flow.note });
        }
        if let Some(last) = flow.out.last_mut() {
            last.then = then;
        }
        Ok(())
    }
}

impl Open<'_> {
    fn is_blank(&self) -> bool {
        self.letters.is_empty() && self.link.is_none() && self.paragraph.inlines.is_empty()
    }

    fn push(&mut self, inline: Inline) {
        match &mut self.link {
            Some((_, shown)) => shown.push(inline),
            None => self.paragraph.inlines.push(inline),
        }
    }
}

/// The level of a heading from the bits for it. Those above them are for lists, and for the numbers of pictures and tables.
pub(crate) fn level(bits: u32) -> u8 {
    if (2..0x400).contains(&bits) { bits.ilog2() as u8 } else { 0 }
}

/// Whether something can be seen, or stands for something that can.
fn is_shown(token: Token<'_>) -> bool {
    !matches!(token, Token::Set(..) | Token::Number(..) | Token::Bytes(code::TABS, _) | Token::Broken)
}

/// The names in the bytes of a code, from a place on. After each is a byte 0, or a 1 if it has another one.
fn names(data: &[u8], from: usize, is_old: bool) -> impl Iterator<Item = String> {
    let data = data.get(from..).unwrap_or_default();
    data.split(|&byte| byte < 2).map(move |part| name(part, is_old))
}

fn unquoted(name: &str) -> String {
    name.replace(['"', '\\', '\n', '\r'], " ")
}
