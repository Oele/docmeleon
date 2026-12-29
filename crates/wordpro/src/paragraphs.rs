//! A paragraph: its runs of text, how they look, and what stands among them.
//!
//! A paragraph names the next one of its text, its style and the text that it is of. Then come runs, each with what it is, what it says
//! of itself, and its data, until the one that is the end of the paragraph; and then what it says of how it stands.

use docmeleon_core::{Error, How, What};
use docmeleon_text::{
    Block, Bookmark, Break, CharProps, Field, FieldKind, Inline, InlineKind, NumberKind, Paragraph, StyleId,
};

use crate::letters::{Attributes, Set, decode, words};
use crate::objects::{Id, Objects, Reading, tag};
use crate::props::{self, Stand};
use crate::read::{Flow, Of, Reader};

/// What a run is.
pub(crate) mod kind {
    pub(crate) const END: u8 = 0x01;
    pub(crate) const TEXT: u8 = 0x02;
    pub(crate) const TABLE: u8 = 0x03;
    pub(crate) const TAB: u8 = 0x04;
    pub(crate) const PAGE_BREAK: u8 = 0x05;
    pub(crate) const FRAME: u8 = 0x06;
    pub(crate) const COLUMN_BREAK: u8 = 0x08;
    pub(crate) const LINE_BREAK: u8 = 0x09;
    pub(crate) const HARD_SPACE: u8 = 0x0a;
    pub(crate) const NUMBER: u8 = 0x0c;
    pub(crate) const SIGN: u8 = 0x0d;
    pub(crate) const WIDE_TEXT: u8 = 0x0e;
    pub(crate) const SECTION: u8 = 0x11;
    /// A tab that says itself where its stop is.
    pub(crate) const PLACED_TAB: u8 = 0x13;
    pub(crate) const PAGE_NUMBER: u8 = 0x14;
    pub(crate) const REMARK: u8 = 0x15;
    /// The name of the file, and how many pages there are.
    pub(crate) const ABOUT_FILE: u8 = 0x16;
    pub(crate) const MARK: u8 = 0x17;
    pub(crate) const FIELD: u8 = 0x19;
    pub(crate) const CLICK_HERE: u8 = 0x1a;
}

/// A paragraph as it stands in the file.
pub(crate) struct Raw<'a> {
    pub(crate) next: Option<Id>,
    pub(crate) previous: Option<Id>,
    pub(crate) style: Option<Id>,
    pub(crate) runs: Vec<Run<'a>>,
    pub(crate) stand: Stand<'a>,
    /// All of it could be read.
    pub(crate) is_whole: bool,
}

/// A run.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Run<'a> {
    pub(crate) kind: u8,
    pub(crate) said: Attributes,
    pub(crate) data: &'a [u8],
}

/// Reads the paragraph with this number.
pub(crate) fn raw<'a>(objects: &'a Objects<'_>, id: Id) -> Option<Raw<'a>> {
    const IS_SHORT: u16 = 1;
    const HAS_NOTICE: u16 = 2;
    let mut numbers = objects.get(Some(id), tag::PARAGRAPH)?;
    let next = numbers.id()?;
    if numbers.is_early() {
        numbers.u16()?;
    }
    let previous = numbers.id()?;
    let is_new = numbers.is_new();
    let flags = if is_new { numbers.u8()?.into() } else { numbers.u16()? };
    let is_short = flags & IS_SHORT != 0;
    if !is_short {
        numbers.u32()?;
    }
    if if is_new { flags & HAS_NOTICE != 0 } else { !is_short } {
        numbers.id()?;
        numbers.u16()?;
        numbers.id()?;
        numbers.u16()?;
    }
    numbers.u16()?;
    let style = numbers.id()?;
    if !is_short {
        // How wide and how high it was on paper.
        numbers.skip(8)?;
    }
    numbers.id()?;
    if !is_short {
        if !is_new {
            numbers.id()?;
        }
        numbers.u16()?;
    }
    let mut raw = Raw { next, previous, style, runs: Vec::new(), stand: Stand::default(), is_whole: false };
    let is_whole = raw.runs(&mut numbers).and_then(|()| props::read(objects, &mut numbers, &mut raw.stand));
    raw.is_whole = is_whole.is_some();
    Some(raw)
}

impl<'a> Raw<'a> {
    fn runs(&mut self, numbers: &mut Reading<'a>) -> Option<()> {
        const HAS_ATTRIBUTES: u8 = 0x80;
        const KIND: u8 = 0x3f;
        loop {
            let kind = numbers.u8()?;
            if kind == 0 {
                return Some(());
            }
            numbers.u8()?;
            let has_any = kind & HAS_ATTRIBUTES != 0;
            let said = if has_any { Attributes::read(numbers)? } else { Attributes::default() };
            let len = numbers.u16()?;
            self.runs.push(Run { kind: kind & KIND, said, data: numbers.take(len.into())? });
        }
    }
}

/// What comes after a paragraph, or begins with it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Turn {
    Break(Break),
    /// Pages with this layout.
    Page(Id),
    /// A stretch of text with this name in the list of the program.
    Section(Id),
}

/// What came of a paragraph.
#[derive(Default)]
pub(crate) struct Read {
    /// Tables and what is in frames, and the paragraph.
    pub(crate) blocks: Vec<Block>,
    /// It begins this, and after it this comes.
    pub(crate) before: Option<Turn>,
    pub(crate) after: Option<Turn>,
}

/// A paragraph that is being read.
struct Open {
    style: Option<usize>,
    inlines: Vec<Inline>,
    /// Fields that have begun, each with where in the paragraph it did.
    fields: Vec<(Option<FieldKind>, usize)>,
    /// What stands beside it.
    beside: Vec<Block>,
}

impl<'a> Reader<'a> {
    /// The paragraph with this number.
    pub(crate) fn paragraph(&mut self, raw: &Raw<'a>, flow: &mut Flow) -> Result<Read, Error> {
        if !raw.is_whole {
            self.damage();
        }
        let style = self.style(raw.style)?;
        let mut open = Open { style, inlines: Vec::new(), fields: Vec::new(), beside: Vec::new() };
        let mut read = Read::default();
        if let Some(start) = flow.start.take() {
            open.inlines.push(Inline::new(InlineKind::Break(start)));
        }
        let mut mark = CharProps::default();
        for (at, run) in raw.runs.iter().enumerate() {
            let is_first = raw.runs[..at].iter().all(|run| run.kind == kind::MARK);
            let is_last = raw.runs[at + 1..].iter().all(|run| matches!(run.kind, kind::END | kind::MARK));
            match run.kind {
                kind::END => mark = self.look(&open, run, true)?.0,
                kind::PAGE_BREAK | kind::COLUMN_BREAK | kind::SECTION if flow.of == Of::Main => {
                    let turn = self.turn_of(run);
                    match turn {
                        Turn::Break(_) | Turn::Page(_) if is_last => read.after = Some(turn),
                        Turn::Break(at) => self.inline(&mut open, run, InlineKind::Break(at))?,
                        // Pages do not change in the middle of a paragraph.
                        _ if !is_first && matches!(turn, Turn::Page(_)) => {
                            self.lose(What::Section, How::Approximated);
                            read.before = Some(turn);
                        }
                        _ => read.before = Some(turn),
                    }
                }
                kind::PAGE_BREAK | kind::COLUMN_BREAK | kind::SECTION => {
                    self.lose(What::Section, How::Dropped);
                }
                _ => self.run(&mut open, run, flow)?,
            }
        }
        // Fields without an end.
        if !open.fields.is_empty() {
            self.lose(What::Field, How::Replaced);
        }
        let paragraph = self.finish(style, raw, flow, mark, open.inlines)?;
        let is_blank = paragraph.is_empty();
        read.blocks.push(Block::Paragraph(paragraph));
        if !open.beside.is_empty() {
            // A paragraph that is only the place where a table hangs is none for a reader.
            if is_blank {
                read.blocks.clear();
            }
            read.blocks.append(&mut open.beside);
        }
        Ok(read)
    }

    fn turn_of(&self, run: &Run<'a>) -> Turn {
        let other = self.objects.reading(run.data).id().flatten();
        match (run.kind, other) {
            (kind::COLUMN_BREAK, _) => Turn::Break(Break::Column),
            (kind::SECTION, Some(id)) => Turn::Section(id),
            (kind::PAGE_BREAK, Some(id)) => Turn::Page(id),
            _ => Turn::Break(Break::Page),
        }
    }

    /// What a run says beyond the style of its paragraph, its style for characters, and the letters that its bytes are.
    fn look(
        &mut self,
        open: &Open,
        run: &Run<'a>,
        is_mark: bool,
    ) -> Result<(CharProps, Option<StyleId>, Set), Error> {
        let said = &run.said;
        let id = match said.style {
            Some(id) if !is_mark => self.character_style(id)?,
            _ => None,
        };
        let mut below = open.style.map_or(&self.document.default_chars, |at| &self.styles[at].chars).clone();
        if let Some(id) = id {
            below = self.document.styles[id.0 as usize].chars.over(&below);
        }
        let mut props = self.fonts.look(said.look, below.size);
        if self.fonts.is_near(said.look, &props) {
            self.lose(What::CharacterFormat, How::Approximated);
        }
        props.hidden = said.is_hidden;
        props.language = said.language.map(Into::into);
        let set = Set::of(props.font.as_deref().or(below.font.as_deref()), said.set);
        // A run says again what its styles do.
        let props = props.without(&below);
        Ok((props, id, set))
    }

    /// Adds something that is not text.
    fn inline(&mut self, open: &mut Open, run: &Run<'a>, kind: InlineKind) -> Result<(), Error> {
        self.budget.memory(2 * size_of::<Inline>())?;
        let (props, style, _) = self.look(open, run, false)?;
        open.inlines.push(Inline { props, style, ..Inline::new(kind) });
        Ok(())
    }

    fn letters(&mut self, open: &mut Open, run: &Run<'a>, bytes: &[u8]) -> Result<(), Error> {
        self.budget.memory(size_of::<Inline>() + 3 * bytes.len())?;
        let (props, style, set) = self.look(open, run, false)?;
        let mut text = decode(set, bytes);
        if text.contains(char::is_control) {
            text = text.replace(char::is_control, " ");
        }
        // Text is cut where the program looked for wrong words, and at each letter that its set does not have.
        let is_open = open.fields.last().is_none_or(|(_, start)| *start < open.inlines.len());
        match open.inlines.last_mut() {
            Some(Inline { props: last, style: last_style, kind: InlineKind::Text(words), .. })
                if is_open && *last == props && *last_style == style =>
            {
                words.push_str(&text);
            }
            _ if text.is_empty() => {}
            _ => open.inlines.push(Inline { props, style, ..Inline::text(text) }),
        }
        Ok(())
    }

    fn run(&mut self, open: &mut Open, run: &Run<'a>, flow: &mut Flow) -> Result<(), Error> {
        let mut numbers = self.objects.reading(run.data);
        match run.kind {
            kind::TEXT | kind::SIGN | kind::WIDE_TEXT => self.letters(open, run, run.data)?,
            kind::HARD_SPACE => self.letters(open, run, b"\xa0")?,
            kind::TAB | kind::PLACED_TAB => self.inline(open, run, InlineKind::Tab)?,
            kind::LINE_BREAK => self.inline(open, run, InlineKind::LineBreak)?,
            kind::TABLE | kind::FRAME => {
                let inside = self.frame(numbers.id().flatten(), flow)?;
                for block in inside {
                    match block {
                        // A picture alone stands in the line.
                        Block::Paragraph(own) if is_picture(&own) => open.inlines.extend(own.inlines),
                        block => open.beside.push(block),
                    }
                }
            }
            kind::PAGE_NUMBER => self.page_number(open, run, numbers, flow)?,
            kind::ABOUT_FILE => {
                let kind = match numbers.u16() {
                    Some(2) => FieldKind::Word("FILENAME".to_owned()),
                    Some(9) => FieldKind::PageCount,
                    _ => {
                        self.lose(What::Field, How::Dropped);
                        return Ok(());
                    }
                };
                self.inline(open, run, InlineKind::Field(Field { kind, result: Vec::new() }))?;
            }
            kind::REMARK => self.lose(What::Comment, How::Dropped),
            kind::MARK => {
                let mark =
                    self.objects.get(numbers.id().flatten(), tag::MARK).and_then(|mut mark| mark.node());
                if let Some(name) = mark.map(|mark| mark.name).filter(|name| !name.is_empty()) {
                    let name = words(name).into();
                    let is_end = is_end(numbers);
                    let place = if is_end { Bookmark::End(name) } else { Bookmark::Start(name) };
                    self.inline(open, run, InlineKind::Bookmark(place))?;
                }
            }
            kind::FIELD | kind::CLICK_HERE => {
                let field = numbers.id().flatten();
                if is_end(numbers) {
                    self.end_field(open, run)?;
                } else {
                    let kind = if run.kind == kind::FIELD { self.field(field) } else { None };
                    open.fields.push((kind, open.inlines.len()));
                    self.budget.memory(size_of::<(Option<FieldKind>, usize)>())?;
                }
            }
            _ => self.lose(What::Unknown, How::Dropped),
        }
        Ok(())
    }

    /// What a field shows, if a document can have that. What it showed last is in the text.
    fn field(&mut self, id: Option<Id>) -> Option<FieldKind> {
        let formula = self.objects.get(id, tag::FIELD).and_then(|mut numbers| {
            numbers.node()?;
            numbers.skip(if numbers.is_new() { 3 } else { 4 })?;
            for _ in 0..3 {
                numbers.id()?;
            }
            numbers.skip(10)?;
            numbers.id()?;
            numbers.id()?;
            numbers.u16()?;
            numbers.words()
        });
        let formula = words(formula.unwrap_or_default());
        let mut parts = formula.split(' ').filter(|part| !part.is_empty());
        let (name, form) = (parts.next().unwrap_or_default(), parts.next().unwrap_or_default());
        let is = |known: &str| name.eq_ignore_ascii_case(known);
        if is("Now()") {
            let is_time = form.starts_with("%T") || form.contains("Time");
            return Some(if is_time { FieldKind::Time } else { FieldKind::Date });
        }
        if is("NumPages") {
            return Some(FieldKind::PageCount);
        }
        // An entry of an index shows nothing. Of the others what they showed stays.
        self.lose(What::Field, if is("Index") { How::Dropped } else { How::Replaced });
        None
    }

    /// Ends the field that began last, with what came since as what it showed.
    fn end_field(&mut self, open: &mut Open, run: &Run<'a>) -> Result<(), Error> {
        let Some((Some(kind), start)) = open.fields.pop() else { return Ok(()) };
        let result: Vec<_> = open.inlines.drain(start.min(open.inlines.len())..).collect();
        if result.is_empty() {
            // One that shows nothing.
            self.lose(What::Field, How::Dropped);
            return Ok(());
        }
        let first = result.first().map(|first| (first.props.clone(), first.style));
        self.inline(open, run, InlineKind::Field(Field { kind, result }))?;
        if let (Some(last), Some((props, style))) = (open.inlines.last_mut(), first) {
            (last.props, last.style) = (props, style);
        }
        Ok(())
    }

    /// The number of the page, with what stands before and behind it.
    fn page_number(
        &mut self,
        open: &mut Open,
        run: &Run<'a>,
        mut numbers: Reading<'a>,
        flow: &mut Flow,
    ) -> Result<(), Error> {
        let mut read = || Some((numbers.u16()?, numbers.words()?, numbers.words()?));
        let Some((kind, before, behind)) = read() else {
            self.damage();
            return Ok(());
        };
        flow.numbers.kind.get_or_insert(number_kind(kind.into()));
        // How many pages come before the first one with a number, and what number that has.
        if let (Some(before), Some(first)) = (numbers.u16(), numbers.u16()) {
            const GOES_ON: u16 = 4 | 2;
            const NOT_SAID: u16 = 9999;
            let goes_on = numbers.u16().is_some_and(|bits| bits & GOES_ON != 0);
            if first < NOT_SAID && !goes_on {
                flow.numbers.start.get_or_insert((first, before));
            }
        }
        if flow.hides_numbers {
            return Ok(());
        }
        self.letters(open, run, before)?;
        self.inline(open, run, InlineKind::Field(Field { kind: FieldKind::PageNumber, result: Vec::new() }))?;
        self.letters(open, run, behind)
    }
}

/// Whether what a run names ends there; it begins at another run.
fn is_end(mut after: Reading<'_>) -> bool {
    after.u8() == Some(2)
}

fn is_picture(own: &Paragraph) -> bool {
    matches!(&own.inlines[..], [Inline { kind: InlineKind::Picture(_), .. }])
}

/// What numbers look like, by their number in the file.
pub(crate) fn number_kind(kind: u32) -> NumberKind {
    match kind {
        2 => NumberKind::UpperLetter,
        3 => NumberKind::LowerLetter,
        4 => NumberKind::UpperRoman,
        5 => NumberKind::LowerRoman,
        _ => NumberKind::Decimal,
    }
}
