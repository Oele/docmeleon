//! A paragraph: its letters, how they look, and the marks among them.

use std::sync::Arc;

use docmeleon_core::{Error, How, Length, What};
use docmeleon_packing::charset;
use docmeleon_text::{
    Alignment, Block, Bookmark, Break, Capitals, CharProps, Field, FieldKind, Inline, InlineKind, Position,
    Strike, Underline,
};

use crate::codes::{self, Code, Cursor, arguments, number, plain};
use crate::fields::{self, PageMark};
use crate::lists;
use crate::pages::{Numbers, is_blank};
use crate::read::{Flow, Marks, Of, Read, Reader};
use crate::styles::{self, Indents};

/// Looks by their numbers.
mod look {
    pub(super) const BOLD: u8 = 1;
    pub(super) const ITALIC: u8 = 2;
    pub(super) const UNDERLINE: u8 = 3;
    pub(super) const WORDS: u8 = 4;
    pub(super) const STRIKE: u8 = 5;
    pub(super) const SUPER: u8 = 6;
    pub(super) const SUB: u8 = 7;
    pub(super) const SMALL_CAPITALS: u8 = 8;
    pub(super) const DOUBLE: u8 = 9;
    /// Nobody may change it, which is nothing that can be seen.
    pub(super) const PROTECTED: u8 = 10;
    pub(super) const CAPITALS: u8 = 11;
    pub(super) const SMALL_LETTERS: u8 = 12;
    pub(super) const INITIALS: u8 = 13;
    /// From here on they are of the paragraph: left, right, centre and both edges.
    pub(super) const LEFT: u8 = 32;
    pub(super) const LAST: u8 = 35;
    /// Another sign over each letter. It has a mark, and no number in files.
    pub(super) const OVERSTRIKE: u8 = 0;
}

/// Commands that show nothing and have no end.
const INDEX: i64 = 8;
const CONTENTS: i64 = 11;
const SEQUENCE: i64 = 4;

/// What is known of a font.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Letters {
    pub(crate) name: Option<Arc<str>>,
    /// Its set of characters.
    pub(crate) set: u16,
    /// They are signs, not letters.
    pub(crate) has_signs: bool,
}

impl Letters {
    /// Those of a font without a name.
    pub(crate) fn new(set: u16) -> Letters {
        Letters { name: None, set, has_signs: false }
    }

    fn decode(&self, bytes: &[u8]) -> String {
        if self.has_signs {
            let sign = |&byte: &u8| char::from_u32(0xf000 + u32::from(byte)).filter(|_| byte > 0x20);
            return bytes.iter().map(|byte| sign(byte).unwrap_or(' ')).collect();
        }
        charset::decode(self.set, bytes).into_owned()
    }
}

/// Words of the file as text, in this set of characters.
pub(crate) fn words(set: u16, bytes: &[u8]) -> String {
    let text = charset::decode(set, &plain(bytes)).into_owned();
    if text.chars().any(char::is_control) { text.replace(char::is_control, " ") } else { text }
}

/// What comes after a paragraph: a page, a column, or a page with the layout of this name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Next<'a> {
    Break(Break),
    Layout(&'a [u8]),
}

/// How letters look, beyond the style of their paragraph.
#[derive(Clone, Debug, Default)]
struct Look {
    /// A bit for each look by its number.
    on: u32,
    letters: Option<Letters>,
    size: Option<Length>,
    color: Option<docmeleon_core::Color>,
}

impl Look {
    fn has(&self, number: u8) -> bool {
        self.on >> number & 1 != 0
    }

    fn props(&self) -> CharProps {
        let has = |number| self.has(number).then_some(true);
        CharProps {
            bold: has(look::BOLD),
            italic: has(look::ITALIC),
            underline: match () {
                () if self.has(look::DOUBLE) => Some(Underline::Double),
                () if self.has(look::UNDERLINE) => Some(Underline::Single),
                () => has(look::WORDS).map(|_| Underline::Words),
            },
            strike: has(look::STRIKE).or(has(look::OVERSTRIKE)).map(|_| Strike::Single),
            position: match () {
                () if self.has(look::SUPER) => Some(Position::Super),
                () => has(look::SUB).map(|_| Position::Sub),
            },
            capitals: match () {
                () if self.has(look::CAPITALS) => Some(Capitals::All),
                () if self.has(look::SMALL_CAPITALS) => Some(Capitals::Small),
                () => has(look::SMALL_LETTERS).map(|_| Capitals::None),
            },
            font: self.letters.as_ref().and_then(|letters| letters.name.clone()),
            size: self.size,
            color: self.color,
            ..CharProps::default()
        }
    }
}

/// A field that has begun, and what is in it.
struct OpenField {
    /// The letter of its mark, and what it is if a document can have it.
    mark: u8,
    kind: Option<FieldKind>,
    inlines: Vec<Inline>,
}

/// A paragraph that is being read.
struct Open {
    style: Option<usize>,
    names_style: bool,
    look: Look,
    /// What it comes to beyond the style, until it changes.
    props: Option<CharProps>,
    /// Letters that still have to be decoded, and the text before them.
    bytes: Vec<u8>,
    text: String,
    /// Whether any letter has come, and whether the last one was of a word.
    has_text: bool,
    is_in_word: bool,
    inlines: Vec<Inline>,
    fields: Vec<OpenField>,
    marks: Marks,
    after: Vec<Block>,
    bands: Vec<(u8, Vec<Block>, Numbers)>,
}

impl Open {
    fn add(&mut self, inline: Inline) {
        match self.fields.last_mut() {
            Some(field) => field.inlines.push(inline),
            None => self.inlines.push(inline),
        }
    }
}

impl<'a> Reader<'a> {
    /// The next paragraph, of which the style has been read.
    pub(crate) fn paragraph(
        &mut self,
        cursor: &mut Cursor<'a>,
        style: Option<&'a [u8]>,
        flow: &mut Flow,
    ) -> Result<Read<'a>, Error> {
        let names_style = style.is_some();
        let style = self.style(style)?;
        let mut open = Open {
            style,
            names_style,
            look: Look::default(),
            props: None,
            bytes: Vec::new(),
            text: String::new(),
            has_text: false,
            is_in_word: false,
            inlines: Vec::new(),
            fields: Vec::new(),
            marks: Marks::default(),
            after: Vec::new(),
            bands: Vec::new(),
        };
        let mut next = None;
        let (mut column, mut page_after, mut keeps_with_previous) = (false, None, false);
        if let Some(style) = style.map(|at| &self.styles[at]) {
            column = style.look.column_before;
            page_after = match () {
                () if style.look.page_after => Some(Break::Page),
                () => style.look.column_after.then_some(Break::Column),
            };
            keeps_with_previous = style.look.keeps_with_previous;
        }
        if flow.of == Of::Main {
            let start = flow.start.take().or(column.then_some(Break::Column));
            open.inlines.extend(start.map(|start| Inline::new(InlineKind::Break(start))));
        }
        loop {
            let code = cursor.next();
            self.budget.work(cursor.steps())?;
            match code {
                Code::Text(text) => self.letters(&mut open, text)?,
                Code::Letter(byte) => {
                    open.has_text = true;
                    if codes::has_pairs(self.parts.set) && byte >= 0x80 {
                        // It is a letter by itself, and not the first half of one.
                        self.decode(&mut open);
                        open.text.push_str(&charset::decode(charset::WINDOWS_WEST, &[byte]));
                    } else {
                        open.bytes.push(byte);
                    }
                }
                Code::Sign(code) => self.sign(&mut open, code)?,
                Code::Look { number, is_on } => self.change_look(&mut open, number, is_on)?,
                Code::Mark(mark) => self.mark(&mut open, mark, &mut next, flow)?,
                Code::Story(mark) => self.inner_text(&mut open, mark, cursor, flow)?,
                Code::Damage => self.damage(),
                Code::End => break,
            }
        }
        self.flush(&mut open)?;
        while let Some(field) = open.fields.pop() {
            // It has no end here: what it shows is text.
            self.lose(What::Field, How::Replaced);
            field.inlines.into_iter().for_each(|inline| open.add(inline));
        }
        if flow.of == Of::Main {
            next = next.or(page_after.map(Next::Break));
            flow.start = match next {
                Some(Next::Break(at)) => Some(at),
                _ => None,
            };
        }
        let mark = self.props(&mut open);
        let paragraph = self.finish(style, &open.marks, flow, mark, open.inlines);
        let mut blocks = vec![Block::Paragraph(paragraph)];
        blocks.append(&mut open.after);
        Ok(Read { blocks, bands: open.bands, next, keeps_with_previous })
    }

    /// What the letters say beyond their paragraph's style.
    fn props(&self, open: &mut Open) -> CharProps {
        let own = open.props.get_or_insert_with(|| {
            let below = open.style.map_or(&self.document.default_chars, |at| &self.styles[at].chars);
            open.look.props().without(below)
        });
        own.clone()
    }

    fn letters(&mut self, open: &mut Open, mut text: &[u8]) -> Result<(), Error> {
        if !std::mem::replace(&mut open.has_text, true) && !open.names_style {
            // Where a style could be named, this is one letter.
            text = text.strip_prefix(b"@").filter(|rest| rest.starts_with(b"@")).unwrap_or(text);
        }
        self.budget.memory(2 * text.len())?;
        for (number, part) in text.split(|&byte| byte == b'\t').enumerate() {
            if number > 0 {
                self.inline(open, InlineKind::Tab)?;
            }
            open.bytes.extend_from_slice(part);
        }
        Ok(())
    }

    /// Decodes the letters that have come.
    fn decode(&self, open: &mut Open) {
        if open.bytes.is_empty() {
            return;
        }
        let style = open.style.map(|at| &self.styles[at].letters);
        let usual = Letters::new(self.parts.set);
        let letters = open.look.letters.as_ref().or(style).unwrap_or(&usual);
        let text = letters.decode(&open.bytes);
        open.bytes.clear();
        open.text.push_str(&text);
    }

    /// Puts the text that has come in the paragraph.
    fn flush(&mut self, open: &mut Open) -> Result<(), Error> {
        self.decode(open);
        if open.text.is_empty() {
            return Ok(());
        }
        let mut text = std::mem::take(&mut open.text);
        if text.contains(char::is_control) {
            text = text.replace(char::is_control, " ");
        }
        // The program shows other letters than there are, which no document can say.
        if open.look.has(look::SMALL_LETTERS) {
            text = text.to_lowercase();
        } else if open.look.has(look::INITIALS) {
            text = initials(&text, open.is_in_word);
        }
        open.is_in_word = text.chars().next_back().is_some_and(char::is_alphanumeric);
        self.budget.memory(size_of::<Inline>() + 2 * text.len())?;
        let props = self.props(open);
        open.add(Inline { props, ..Inline::text(text) });
        Ok(())
    }

    /// Adds something that is not text.
    fn inline(&mut self, open: &mut Open, kind: InlineKind) -> Result<(), Error> {
        self.flush(open)?;
        self.budget.memory(2 * size_of::<Inline>())?;
        let props = self.props(open);
        open.is_in_word = false;
        open.add(Inline { props, ..Inline::new(kind) });
        Ok(())
    }

    /// A code that is no letter.
    fn sign(&mut self, open: &mut Open, code: u8) -> Result<(), Error> {
        open.has_text = true;
        match (code, lists::sign(code)) {
            (0x0a, _) => self.inline(open, InlineKind::LineBreak)?,
            (0x09, _) => self.inline(open, InlineKind::Tab)?,
            (_, Some(sign)) => {
                self.decode(open);
                open.text.push(sign);
            }
            _ => self.lose(What::Character, How::Dropped),
        }
        Ok(())
    }

    fn change_look(&mut self, open: &mut Open, number: u8, is_on: bool) -> Result<(), Error> {
        if (look::LEFT..=look::LAST).contains(&number) {
            if is_on {
                let known = [Alignment::Left, Alignment::Right, Alignment::Center, Alignment::Justify];
                open.marks.alignment = Some(known[usize::from(number - look::LEFT)]);
            }
            return Ok(());
        }
        if !(look::BOLD..32).contains(&number) {
            self.lose(What::CharacterFormat, How::Dropped);
            return Ok(());
        }
        self.flush(open)?;
        let bit = 1 << number;
        let is_new = open.look.on & bit == 0;
        open.look.on = if is_on { open.look.on | bit } else { open.look.on & !bit };
        open.props = None;
        if is_on && is_new {
            match number {
                look::SMALL_LETTERS | look::INITIALS => self.lose(What::CharacterFormat, How::Replaced),
                look::BOLD..=look::DOUBLE | look::CAPITALS => {}
                look::PROTECTED => self.lose(What::Own, How::Dropped),
                _ => self.lose(What::CharacterFormat, How::Dropped),
            }
        }
        Ok(())
    }

    /// A mark with a text of its own.
    fn inner_text(
        &mut self,
        open: &mut Open,
        mark: &'a [u8],
        cursor: &mut Cursor<'a>,
        flow: &Flow,
    ) -> Result<(), Error> {
        match mark {
            [b'F', ..] => {
                self.flush(open)?;
                let blocks = self.counted_apart(cursor, &mut Flow::new(Of::Note))?;
                let id = self.note(blocks)?;
                self.inline(open, InlineKind::Note(id))
            }
            [b'H' | b'h', bits @ ..] => {
                let mut inner = Flow::new(Of::Band);
                inner.tabs.clone_from(&flow.tabs);
                let blocks = self.counted_apart(cursor, &mut inner)?;
                let bits = plain(bits).first().copied().unwrap_or(0);
                if !is_blank(&blocks) || flow.of == Of::Main {
                    open.bands.push((bits, blocks, inner.numbers));
                }
                Ok(())
            }
            _ => {
                // A remark.
                self.lose(What::Comment, How::Dropped);
                cursor.skip();
                self.budget.work(cursor.steps())
            }
        }
    }

    /// What stands between `<:` and `>`.
    fn mark(
        &mut self,
        open: &mut Open,
        mark: &'a [u8],
        next: &mut Option<Next<'a>>,
        flow: &mut Flow,
    ) -> Result<(), Error> {
        let Some((&kind, rest)) = mark.split_first() else { return Ok(()) };
        match kind {
            // How high and wide the paragraph was, and something that changes nothing that can be seen.
            b'#' | b's' => {}
            b'f' => {
                self.flush(open)?;
                self.change_font(&mut open.look, rest);
                open.props = None;
            }
            b'S' => {
                open.marks.spacing =
                    rest.strip_prefix(b"+").and_then(|amount| styles::spacing(number(amount)));
            }
            b'I' => {
                let mut places = arguments(rest).map(|place| number(place).clamp(-31_680, 31_680));
                let mut next = || places.next().unwrap_or(0);
                let (all, first, rest_of_lines, right) = (next(), next(), next(), next());
                open.marks.indents = Some(Indents { all, first, rest: rest_of_lines, right });
            }
            b'R' => {
                // The first number is 1 if there are any.
                let mut values = arguments(rest).map(number);
                open.marks.tabs = values.next().filter(|&n| n != 0).map(|_| {
                    let count = values.next().unwrap_or(0);
                    styles::tabs(count, values)
                });
            }
            b'p' => {
                const OTHER_LAYOUT: u8 = 0x80;
                let mark = plain(rest);
                let has_layout = mark.first().is_some_and(|flags| flags & OTHER_LAYOUT != 0);
                // The number is one letter, mostly written as four.
                let name = rest.get(if rest.starts_with(b"<") { 4 } else { 1 }..);
                *next = Some(match name.filter(|name| has_layout && !name.is_empty()) {
                    Some(name) if flow.of == Of::Main => Next::Layout(name),
                    _ => Next::Break(Break::Page),
                });
            }
            b'c' => *next = Some(Next::Break(Break::Column)),
            b't' | b'A' => {
                let blocks = self.frame_in_text(number(rest), flow)?;
                open.after.extend(blocks);
            }
            b'P' => self.page_number(open, rest, flow)?,
            b'B' => {
                for code in plain(rest) {
                    self.sign(open, code)?;
                }
            }
            b'Z' => {
                let (is_end, name) = rest.strip_prefix(b"~").map_or((false, rest), |name| (true, name));
                let name = self.words(name).into();
                let place = if is_end { Bookmark::End(name) } else { Bookmark::Start(name) };
                self.inline(open, InlineKind::Bookmark(place))?;
            }
            b'X' => self.command(open, rest)?,
            b'M' | b'e' => self.merge(open, kind, rest)?,
            b'D' | b'r' | b'k' => {
                let what = match kind {
                    b'D' => "DATE",
                    b'r' => "SAVEDATE",
                    _ => "CREATEDATE",
                };
                let date = fields::date(what, rest.first().copied().unwrap_or(0));
                self.lose(What::Field, How::Approximated);
                self.inline(open, InlineKind::Field(Field { kind: date, result: Vec::new() }))?;
            }
            b'd' => self.information_field(open, rest)?,
            b'V' | b'v' => self.lose(What::Revision, How::Dropped),
            b'O' => {
                self.flush(open)?;
                let bit = 1 << look::OVERSTRIKE;
                if rest.starts_with(b"+") {
                    self.lose(What::CharacterFormat, How::Approximated);
                    open.look.on |= bit;
                } else {
                    open.look.on &= !bit;
                }
                open.props = None;
            }
            b'U' | b'G' | b'W' => self.lose(What::CharacterFormat, How::Dropped),
            b'b' => self.lose(What::Field, How::Dropped),
            _ => self.lose(What::Unknown, How::Dropped),
        }
        Ok(())
    }

    /// A size, a font behind a letter that says what family it is of, and a colour. What is not there is as in the style.
    fn change_font(&mut self, look: &mut Look, mark: &[u8]) {
        let mut parts = arguments(mark);
        let mut next = || parts.next().unwrap_or_default();
        let (size, font) = (next(), next());
        let colors = [next(), next(), next()];
        look.size = styles::size(number(size));
        look.letters = font.split_first().filter(|(_, name)| !name.is_empty()).map(|(family, name)| {
            // The letter is a code below 0x60, as others are.
            self.font(name, Some(family.wrapping_sub(0x20)))
        });
        look.color = (!colors[0].is_empty()).then(|| {
            let [red, green, blue] = colors.map(|part| number(part).clamp(0, 255));
            styles::color(red | green << 8 | blue << 16)
        });
    }

    /// The number of the page, with what stands before it.
    fn page_number(&mut self, open: &mut Open, mark: &'a [u8], flow: &mut Flow) -> Result<(), Error> {
        let page = PageMark::of(mark);
        if flow.hides_numbers {
            return Ok(());
        }
        let mut kind = fields::page_number(page.kind);
        if flow.of == Of::Band {
            flow.numbers.start = flow.numbers.start.or(page.start);
            if *flow.numbers.kind.get_or_insert(page.kind) == page.kind {
                kind = FieldKind::PageNumber;
            }
        }
        if !page.before.is_empty() {
            self.decode(open);
            open.text.push_str(&words(self.parts.set, page.before));
        }
        self.inline(open, InlineKind::Field(Field { kind, result: Vec::new() }))
    }

    /// A command, which shows what stands between it and the same with a `~`.
    fn command(&mut self, open: &mut Open, mark: &[u8]) -> Result<(), Error> {
        if mark.starts_with(b"~") {
            return self.end_field(open, b'X');
        }
        let at = mark.iter().position(|&byte| byte == b';').unwrap_or(mark.len());
        let mut numbers = mark[..at].splitn(2, |&byte| byte == b',').map(number);
        let (kind, count) = (numbers.next().unwrap_or(0), numbers.next().unwrap_or(0));
        let text = self.words(mark.get(at + 1..).unwrap_or_default());
        let known = fields::command(kind, count, &text);
        if matches!(kind, INDEX | CONTENTS | SEQUENCE) {
            // These have no end.
            let Some((kind, shown)) = known else {
                self.lose(What::Field, How::Dropped);
                return Ok(());
            };
            self.flush(open)?;
            let props = self.props(open);
            let result = shown.map(|text| Inline { props, ..Inline::text(text) }).into_iter().collect();
            return self.inline(open, InlineKind::Field(Field { kind, result }));
        }
        self.flush(open)?;
        if known.is_none() {
            // What it showed last stays as text.
            self.lose(What::Field, How::Replaced);
        }
        self.begin_field(open, b'X', known.map(|(kind, _)| kind))
    }

    /// A field of a letter that is sent to many, or of a database: `<:M` and `<:e` with its name, what it showed, and the same
    /// without a name.
    fn merge(&mut self, open: &mut Open, mark: u8, name: &[u8]) -> Result<(), Error> {
        if name.is_empty() {
            return self.end_field(open, mark);
        }
        self.flush(open)?;
        let name = if mark == b'e' { name.rsplit(|&byte| byte == b',').next().unwrap_or(name) } else { name };
        let kind = fields::merge(self.words(name).trim_start_matches('&')).map(|(kind, _)| kind);
        self.begin_field(open, mark, kind)
    }

    fn begin_field(&mut self, open: &mut Open, mark: u8, kind: Option<FieldKind>) -> Result<(), Error> {
        self.budget.memory(size_of::<OpenField>())?;
        self.budget.depth(open.fields.len())?;
        open.fields.push(OpenField { mark, kind, inlines: Vec::new() });
        Ok(())
    }

    /// The end of the last field with this mark.
    fn end_field(&mut self, open: &mut Open, mark: u8) -> Result<(), Error> {
        self.flush(open)?;
        if open.fields.last().is_none_or(|field| field.mark != mark) {
            return Ok(());
        }
        let Some(field) = open.fields.pop() else { return Ok(()) };
        match field.kind {
            Some(kind) => self.inline(open, InlineKind::Field(Field { kind, result: field.inlines }))?,
            None => field.inlines.into_iter().for_each(|inline| open.add(inline)),
        }
        Ok(())
    }

    /// Something that the document says of itself.
    fn information_field(&mut self, open: &mut Open, mark: &[u8]) -> Result<(), Error> {
        let number = fields::information(mark);
        let field = match number {
            Some(1) => "FILENAME",
            Some(2) => "FILENAME \\p",
            Some(3) => "TEMPLATE",
            Some(6) => "REVNUM",
            _ => {
                // What it shows is in the file, but for dates.
                let line = match number {
                    Some(7) => Some(0),
                    Some(n @ 8..=11) => Some(usize::from(n) - 7),
                    Some(n @ 12..=15) => Some(usize::from(n) + 3),
                    _ => None,
                };
                let info = crate::file::find(&self.parts.nodes, "desc");
                let text = line.zip(info).map(|(line, info)| self.words(info.words(line)));
                self.lose(What::Field, if text.is_some() { How::Replaced } else { How::Dropped });
                self.decode(open);
                open.text.push_str(&text.unwrap_or_default());
                return Ok(());
            }
        };
        self.lose(What::Field, How::Approximated);
        self.inline(
            open,
            InlineKind::Field(Field { kind: FieldKind::Word(field.into()), result: Vec::new() }),
        )
    }
}

/// The text with a capital at the start of each word.
fn initials(text: &str, mut is_in_word: bool) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        let is_letter = c.is_alphanumeric() || c == '\'' || c == '’';
        if is_letter && !is_in_word {
            out.extend(c.to_uppercase())
        } else {
            out.push(c)
        }
        is_in_word = is_letter;
    }
    out
}
