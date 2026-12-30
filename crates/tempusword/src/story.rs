//! From the codes of a text to paragraphs.

use std::collections::BTreeMap;
use std::sync::Arc;

use docmeleon_core::{Error, How, Place, What};
use docmeleon_packing::charset;
use docmeleon_text::{
    Block, Bookmark, Break, CharProps, Field, FieldKind, Inline, InlineKind, Label, NumberKind, Paragraph,
    SectionStart,
};

use crate::file::{Area, Code, codes, word};
use crate::fonts::{Face, Signs};
use crate::indents::{self, Line, Shape, Tab};
use crate::looks::Look;
use crate::read::Reader;

/// How many dots a letter may be away from the one before it, back and forth, to be only a gap between the two.
const GAPS: std::ops::RangeInclusive<i32> = -8..=90;
/// What begins something that the program fills in.
const FILLED: u8 = b'`';
/// Short codes for more than looks, and those that end them.
mod code {
    /// A setting of a paragraph that is not known.
    pub(crate) const SETTING: u8 = 0x5f;
    pub(crate) const NUMBER: u8 = 0x72;
    pub(crate) const NUMBER_END: u8 = 0x73;
    pub(crate) const FIELD: u8 = 0x74;
    pub(crate) const FIELD_END: u8 = 0x75;
    pub(crate) const TARGET: u8 = 0x78;
    pub(crate) const TARGET_END: u8 = 0x79;
    pub(crate) const REFERENCE: u8 = 0x7a;
    pub(crate) const REFERENCE_END: u8 = 0x7b;
    /// Digits, the first of which ends a row of them.
    pub(crate) const DIGITS: std::ops::RangeInclusive<u8> = 0xe0..=0xf0;
}

/// Something in a paragraph.
#[derive(Clone, Debug)]
struct Piece {
    look: Look,
    kind: Kind,
}

#[derive(Clone, Debug)]
enum Kind {
    Text(String),
    Tab,
    Break(Break),
    Field(FieldKind, Vec<Piece>),
    Place(Arc<str>),
}

/// How a line goes on in the next one.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Joint {
    /// It does not.
    #[default]
    None,
    /// With a space, if there is not something else at which a line may end.
    Line,
    /// With a space, behind a hyphen or a stroke.
    Space,
    /// Behind a hyphen of the program, that no line ended with yet.
    Parted,
    /// Behind one at the end of a line.
    Hyphen,
}

/// Something between two short codes.
#[derive(Clone, Debug)]
struct Span {
    code: u8,
    /// The place of its first piece.
    from: usize,
    digits: Vec<u8>,
}

/// What a file says where a page begins.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct PageStart {
    /// The number that it shows.
    pub number: u16,
    /// The numbers of its layout, its header and its footer, counted from 1.
    pub layout: u16,
    pub header: u8,
    pub footer: u8,
}

impl PageStart {
    /// Whether they are the same but for their number.
    fn is_like(&self, other: &PageStart) -> bool {
        PageStart { number: other.number, ..*self } == *other
    }
}

/// Text on pages of the same kind.
#[derive(Clone, Debug)]
pub(crate) struct Part {
    pub start: SectionStart,
    pub page: PageStart,
    /// Whether the numbers of its pages do not go on.
    pub is_counted_anew: bool,
    pub blocks: Vec<Block>,
}

/// Text that is being read.
pub(crate) struct Story<'r, 'a> {
    to: &'r mut Reader<'a>,
    is_body: bool,
    shift: [i32; 2],
    parts: Vec<Part>,
    page: PageStart,
    is_page_start: bool,
    /// Whether this is the line that only says what the page is.
    is_head: bool,
    /// Whether a page ended here because it was asked for.
    is_broken: bool,
    /// What the text goes on with after this paragraph.
    next: Option<Part>,
    tab_set: usize,
    look: Look,
    gap: i32,
    is_over: bool,
    joint: Joint,
    pieces: Vec<Piece>,
    span: Option<Span>,
    label: Vec<Piece>,
    line: Line,
    is_line_open: bool,
    lines: Vec<Line>,
    /// Where the next letter is about, in dots; where the line or the last tab on it ended; and what that tab was.
    x: i32,
    from: i32,
    tab: u8,
    tabs: Vec<Tab>,
    style: Option<u8>,
    level: Option<u8>,
    indents: Option<[u16; 3]>,
    heights: Option<[u16; 2]>,
}

impl<'r, 'a> Story<'r, 'a> {
    /// Reads the text of the file.
    pub(crate) fn body(to: &'r mut Reader<'a>) -> Result<Vec<Part>, Error> {
        let area = to.parts.text;
        Story::new(to, true, [0; 2]).run(area)
    }

    /// Reads a header or a footer. More is free at its left and at its right than in the text.
    pub(crate) fn band(to: &'r mut Reader<'a>, area: Area<'a>, shift: [i32; 2]) -> Result<Vec<Block>, Error> {
        let parts = Story::new(to, false, shift).run(area)?;
        Ok(parts.into_iter().flat_map(|part| part.blocks).collect())
    }

    fn new(to: &'r mut Reader<'a>, is_body: bool, shift: [i32; 2]) -> Story<'r, 'a> {
        let page = PageStart { number: 1, ..PageStart::default() };
        let first = Part { start: SectionStart::Page, page, is_counted_anew: false, blocks: Vec::new() };
        Story {
            to,
            is_body,
            shift,
            parts: vec![first],
            page,
            is_page_start: true,
            is_head: false,
            is_broken: false,
            next: None,
            tab_set: 0,
            look: Look::default(),
            gap: 0,
            is_over: false,
            joint: Joint::None,
            pieces: Vec::new(),
            span: None,
            label: Vec::new(),
            line: Line::default(),
            is_line_open: false,
            lines: Vec::new(),
            x: 0,
            from: 0,
            tab: 9,
            tabs: Vec::new(),
            style: None,
            level: None,
            indents: None,
            heights: None,
        }
    }

    fn lose(&mut self, what: What, how: How, place: usize) {
        self.to.losses.add(what, how, Place::Byte(place as u64));
    }

    fn run(mut self, area: Area<'a>) -> Result<Vec<Part>, Error> {
        self.to.budget.work(area.data.len())?;
        let mut nothing = false;
        for (place, code) in codes(area, self.is_body) {
            let was_nothing = std::mem::replace(&mut nothing, code == Code::Control(0));
            if !matches!(code, Code::Control(0x0f | 0x10)) {
                self.settle(place)?;
            }
            match code {
                Code::Letters(letters) => self.letters(place, letters)?,
                Code::Control(0) => {
                    // Where nothing is, the file was cut or never whole.
                    if !was_nothing {
                        self.lose(What::Damage, How::Dropped, place);
                    }
                }
                Code::Control(control) => self.control(place, control)?,
                Code::Short(code) => self.short(place, code)?,
                Code::Long(kind, data) => self.long(place, kind, data)?,
                Code::PageEnd(kind) => self.page_end(kind)?,
                Code::Unknown => self.lose(What::Unknown, How::Dropped, place),
            }
        }
        let end = area.place + area.data.len();
        self.settle(end)?;
        if self.is_going_on() {
            self.end(end)?;
        }
        Ok(self.parts)
    }

    /// Whether something of a paragraph is there that did not end yet.
    fn is_going_on(&self) -> bool {
        !self.pieces.is_empty() || !self.label.is_empty() || !self.lines.is_empty()
    }

    fn face(&self) -> &Face {
        &self.to.faces[usize::from(self.look.font) % self.to.faces.len()]
    }

    fn control(&mut self, place: usize, control: u8) -> Result<(), Error> {
        match control {
            // The end of an area.
            0x02 => {}
            0x03 => self.joint = Joint::Space,
            0x05 => self.show("\u{ad}")?,
            0x06 => self.joint = Joint::Parted,
            0x07 => self.show("\u{a0}")?,
            0x08 => self.is_over = true,
            0x09..=0x0b | 0x11 => {
                self.join(&[])?;
                let stops = self.to.parts.tabs.get(self.tab_set).map_or(&[][..], |set| set);
                self.to.budget.work(stops.len())?;
                self.to.budget.memory(size_of::<Tab>())?;
                let to = stops.iter().position(|stop| stop.kind == control && indents::place(stop) > self.x);
                self.tabs.push(Tab { kind: control, from: self.from, to });
                self.x = to.map_or(self.x, |to| indents::place(&stops[to]));
                (self.from, self.tab) = (self.x, control);
                self.put(Kind::Tab)?;
            }
            0x0d if std::mem::take(&mut self.is_head) => {}
            0x0d if !self.to.is_line_by_line => self.end_line()?,
            0x0d | 0x0e => self.end(place)?,
            0x0f => self.gap = self.gap.saturating_add(1),
            0x10 => self.gap = self.gap.saturating_sub(1),
            _ => self.lose(What::Unknown, How::Dropped, place),
        }
        Ok(())
    }

    fn end_line(&mut self) -> Result<(), Error> {
        self.to.budget.memory(size_of::<Line>())?;
        self.lines.push(std::mem::take(&mut self.line));
        self.joint = match self.joint {
            Joint::Parted => Joint::Hyphen,
            Joint::Space => Joint::Space,
            _ => Joint::Line,
        };
        // All that was said of letters is said again on the next line.
        self.look = self.look.of_next_line();
        (self.x, self.from, self.tab, self.is_line_open) = (0, 0, 9, false);
        Ok(())
    }

    fn page_end(&mut self, kind: u8) -> Result<(), Error> {
        if self.is_line_open {
            self.end_line()?;
        }
        // A column ends where it is full.
        if kind == 15 {
            return Ok(());
        }
        self.is_page_start = true;
        if kind == 13 {
            return Ok(());
        }
        if self.is_going_on() {
            if self.joint == Joint::Hyphen {
                self.text("-")?;
            }
            self.joint = Joint::None;
            self.put(Kind::Break(Break::Page))?;
            self.is_line_open = false;
        } else {
            self.is_broken = true;
        }
        Ok(())
    }

    fn long(&mut self, place: usize, kind: u8, data: &[u8]) -> Result<(), Error> {
        let byte = |at: usize| data.get(at).copied().unwrap_or(0);
        match kind {
            0x20 => self.line.height = byte(0).into(),
            0x21 => {
                self.line.sides = [0, 2].map(|at| word(data, at));
                self.x = self.line.sides[0].into();
                self.from = self.x;
            }
            0x22 => {
                self.line.alignment = byte(0);
                if byte(0) > 3 {
                    self.lose(What::ParagraphFormat, How::Dropped, place);
                }
            }
            0x24 => self.level = Some(byte(0)),
            0x25 => self.tab_set = word(data, 1).into(),
            0x26 => {
                if std::mem::take(&mut self.is_page_start) && self.is_body {
                    self.tab_set = word(data, 2).into();
                    let layout = word(data, 4) & 0x7fff;
                    let page = PageStart { number: word(data, 0), layout, header: byte(6), footer: byte(7) };
                    self.page_start(page)?;
                    self.is_head = true;
                }
            }
            0x28 => {
                // Without the name of a file it is a frame that was drawn.
                let is_picture =
                    data.get(26..).is_some_and(|name| name.first().is_some_and(u8::is_ascii_graphic));
                self.lose(if is_picture { What::Picture } else { What::Object }, How::Dropped, place);
            }
            0x29 => self.lose(What::Object, How::Dropped, place),
            0x2a => self.indents = Some([0, 2, 4].map(|at| word(data, at))),
            0x2b => self.heights = Some([byte(0).into(), byte(1).into()]),
            0xdd => self.style = Some(byte(0)),
            _ => self.lose(What::Unknown, How::Dropped, place),
        }
        Ok(())
    }

    fn page_start(&mut self, page: PageStart) -> Result<(), Error> {
        let before = std::mem::replace(&mut self.page, page);
        let is_first = self.parts.len() == 1 && self.parts[0].blocks.is_empty() && !self.is_going_on();
        let is_counted_anew = page.number != if is_first { 1 } else { before.number.wrapping_add(1) };
        if is_first {
            self.parts[0] = Part { start: SectionStart::Page, page, is_counted_anew, blocks: Vec::new() };
            return Ok(());
        }
        if !is_counted_anew && page.is_like(&before) {
            return Ok(());
        }
        self.to.budget.memory(size_of::<Part>())?;
        let is_going_on = self.is_going_on();
        let start = if is_going_on { SectionStart::Continuous } else { SectionStart::Page };
        let part = Part { start, page, is_counted_anew, blocks: Vec::new() };
        // Of a section that begins amid a page the headers are for the page after it. So the paragraph that runs on
        // to this page is already of its section, but for what holds for the text itself.
        let is_for_text = is_counted_anew || page.layout != before.layout;
        if is_going_on && (is_for_text || self.parts.last().is_none_or(|part| part.blocks.is_empty())) {
            self.next = Some(part);
        } else {
            self.is_broken &= is_going_on;
            self.parts.push(part);
        }
        Ok(())
    }

    fn short(&mut self, place: usize, code: u8) -> Result<(), Error> {
        match code {
            code::SETTING => self.lose(What::ParagraphFormat, How::Dropped, place),
            code::NUMBER | code::FIELD | code::TARGET | code::REFERENCE => {
                if code != code::NUMBER {
                    self.join(&[])?;
                }
                self.span = Some(Span { code, from: self.pieces.len(), digits: Vec::new() });
            }
            code::NUMBER_END | code::FIELD_END | code::TARGET_END | code::REFERENCE_END => {
                match self.span.take() {
                    Some(span) if span.from <= self.pieces.len() => self.close(place, code, span)?,
                    _ => self.lose(What::Unknown, How::Dropped, place),
                }
            }
            digit if code::DIGITS.contains(&digit) => match &mut self.span {
                Some(span) => {
                    self.to.budget.memory(1)?;
                    span.digits.push(digit);
                }
                None => self.lose(What::Unknown, How::Dropped, place),
            },
            // On and off around blanks, in one file. What it looks like is not known.
            0x50 | 0x51 => self.lose(What::CharacterFormat, How::Dropped, place),
            _ => {
                if !self.look.take(code) {
                    self.lose(What::Unknown, How::Dropped, place);
                }
            }
        }
        Ok(())
    }

    /// Takes what is between two short codes for what it is.
    fn close(&mut self, place: usize, code: u8, span: Span) -> Result<(), Error> {
        let digits = span.digits.iter().map(|digit| digit.wrapping_sub(0xe1));
        // So many digits of a number, from one on.
        let number = |from: usize, len: usize| {
            digits.clone().skip(from).take(len).fold(0, |n, digit| n << 4 | u32::from(digit))
        };
        let shown = self.pieces.split_off(span.from);
        let (kind, shown) = match (span.code, code) {
            (code::NUMBER, code::NUMBER_END) if span.from == 0 && self.label.is_empty() => {
                self.label = shown;
                return Ok(());
            }
            (code::NUMBER, code::NUMBER_END) => {
                self.lose(What::List, How::Replaced, place);
                self.pieces.extend(shown);
                return Ok(());
            }
            // Fields of other documents have only numbers here.
            (code::FIELD, code::FIELD_END) if digits.clone().next() == Some(2) => {
                (FieldKind::Word(format!("MERGEFIELD \"Feld{}\"", number(1, 2))), shown)
            }
            (code::FIELD, code::FIELD_END) => {
                self.lose(What::Field, How::Replaced, place);
                self.pieces.extend(shown);
                return Ok(());
            }
            (code::TARGET, code::TARGET_END) => {
                self.pieces.extend(shown);
                let target = number(0, 5);
                if self.to.places.insert(target) {
                    self.put(Kind::Place(place_name(target).into()))?;
                }
                return Ok(());
            }
            (code::REFERENCE, code::REFERENCE_END) if self.to.targets.contains(&number(2, 4)) => {
                (FieldKind::Word(format!("PAGEREF {} \\h", place_name(number(2, 4)))), shown)
            }
            (_, code) => {
                let what = if code == code::REFERENCE_END { What::Field } else { What::Unknown };
                self.lose(what, How::Replaced, place);
                self.pieces.extend(shown);
                return Ok(());
            }
        };
        self.put(Kind::Field(kind, shown))
    }

    fn letters(&mut self, place: usize, letters: &[u8]) -> Result<(), Error> {
        self.join(letters)?;
        let mut rest = letters;
        if std::mem::take(&mut self.is_over) {
            rest = self.over(place, letters)?;
        }
        let is_text = self.face().signs == Signs::Letters;
        while let Some(at) = rest.iter().position(|&byte| byte == FILLED).filter(|_| is_text) {
            let (before, filled) = rest.split_at(at);
            self.plain(place, before)?;
            let len = match Filled::of(&filled[1..]) {
                Some((what, len)) => {
                    self.fill(place, what)?;
                    len
                }
                None => {
                    self.plain(place, &filled[..1])?;
                    0
                }
            };
            rest = &filled[1 + len..];
        }
        self.plain(place, rest)
    }

    fn plain(&mut self, place: usize, letters: &[u8]) -> Result<(), Error> {
        let face = self.face();
        let text: String = letters.iter().map(|&byte| face.letter(byte)).collect();
        if text.contains(charset::UNKNOWN) {
            self.lose(What::Character, How::Replaced, place);
        }
        self.text(&text)
    }

    /// Letters where what goes before them is settled.
    fn text(&mut self, text: &str) -> Result<(), Error> {
        if text.is_empty() {
            return Ok(());
        }
        self.to.budget.memory(text.len())?;
        let width = self.look.width(self.face());
        let count = i32::try_from(text.chars().count()).unwrap_or(i32::MAX);
        self.x = self.x.saturating_add(match self.tab {
            9 => width.saturating_mul(count),
            17 => width.saturating_mul(count) / 2,
            // They end at the stop.
            _ => 0,
        });
        (self.is_line_open, self.is_head) = (true, false);
        let from = self.span.as_ref().map_or(0, |span| span.from);
        if self.pieces.len() > from
            && let Some(Piece { look, kind: Kind::Text(last) }) = self.pieces.last_mut()
            && *look == self.look
        {
            last.push_str(text);
            return Ok(());
        }
        self.put(Kind::Text(text.to_owned()))
    }

    /// The same behind what the line before ended with.
    fn show(&mut self, text: &str) -> Result<(), Error> {
        self.join(&[])?;
        self.text(text)
    }

    fn put(&mut self, kind: Kind) -> Result<(), Error> {
        self.to.budget.memory(size_of::<Piece>() + 2 * size_of::<Inline>())?;
        (self.is_line_open, self.is_head) = (true, false);
        self.pieces.push(Piece { look: self.look, kind });
        Ok(())
    }

    /// The last letters, if nothing else is behind them.
    fn last_text(&mut self) -> Option<(&mut Look, &mut String)> {
        match self.pieces.last_mut() {
            Some(Piece { look, kind: Kind::Text(text) }) => Some((look, text)),
            _ => None,
        }
    }

    /// Puts what is between two lines, now that it is known what the next one begins with.
    fn join(&mut self, next: &[u8]) -> Result<(), Error> {
        let joint = std::mem::take(&mut self.joint);
        let look = self.look;
        match joint {
            Joint::None => Ok(()),
            Joint::Parted => self.text("\u{ad}"),
            Joint::Hyphen => {
                if let Some((_, text)) = self.last_text() {
                    unpart(text, next);
                }
                Ok(())
            }
            Joint::Line | Joint::Space => {
                let is_behind_field = matches!(self.pieces.last(), Some(Piece { kind: Kind::Field(..), .. }));
                let look = match self.last_text() {
                    Some((_, text)) if joint == Joint::Line && ends_line(text, next) => return Ok(()),
                    Some((before, _)) if before.is_underlined() && !look.is_underlined() => {
                        before.not_underlined()
                    }
                    Some((before, _)) => *before,
                    None if is_behind_field => look,
                    None => return Ok(()),
                };
                self.to.budget.memory(1)?;
                let new = std::mem::replace(&mut self.look, look.with_gap(0));
                self.text(" ")?;
                self.look = new;
                Ok(())
            }
        }
    }

    /// Letters of which the first stands over the last one that was there. What is left of them.
    fn over<'b>(&mut self, place: usize, letters: &'b [u8]) -> Result<&'b [u8], Error> {
        let Some((first, rest)) = letters.split_first() else { return Ok(letters) };
        let above = self.face().letter(*first);
        if let Some((_, text)) = self.last_text()
            && let Some(below) = text.pop()
        {
            match both(below, above).or_else(|| both(above, below)) {
                Some(letter) => text.push(letter),
                None => {
                    text.push(below);
                    self.lose(What::Character, How::Approximated, place);
                    return Ok(letters);
                }
            }
            return Ok(rest);
        }
        self.lose(What::Character, How::Approximated, place);
        Ok(letters)
    }

    /// Makes a gap behind the last letter, if there is one.
    fn settle(&mut self, place: usize) -> Result<(), Error> {
        let gap = std::mem::take(&mut self.gap);
        if gap == 0 {
            return Ok(());
        }
        self.x = self.x.saturating_add(gap);
        let from = self.span.as_ref().map_or(0, |span| span.from);
        if self.pieces.len() > from
            && self.is_line_open
            && GAPS.contains(&gap)
            && let Some((look, text)) = self.last_text()
            && let Some(letter) = text.pop()
        {
            let look = look.with_gap(gap as i16);
            if text.is_empty() {
                self.pieces.pop();
            }
            self.to.budget.memory(size_of::<Piece>() + size_of::<Inline>() + 4)?;
            self.pieces.push(Piece { look, kind: Kind::Text(letter.into()) });
        } else {
            self.lose(What::CharacterFormat, How::Dropped, place);
        }
        Ok(())
    }

    /// Something that the program fills in.
    fn fill(&mut self, place: usize, what: Filled) -> Result<(), Error> {
        let [day, month, year] = self.to.parts.saved;
        let date = |form: &str, n: u16| (FieldKind::Word(format!("DATE \\@ \"{form}\"")), n.to_string());
        let (kind, shown) = match what {
            Filled::Page => {
                let shown = if self.is_body { self.page.number.to_string() } else { String::new() };
                (FieldKind::PageNumber, shown)
            }
            Filled::Pages => (FieldKind::PageCount, String::new()),
            Filled::Day => date("d", day.into()),
            Filled::Month => date("M", month.into()),
            // The century is not in the file.
            Filled::Year => date("yyyy", u16::from(year) + if year < 80 { 2000 } else { 1900 }),
            Filled::Variable(number) => {
                return match self.to.variables.get(&number) {
                    Some(variable) if self.is_body || !variable.has_more => {
                        let text = variable.text.clone();
                        self.text(&text)
                    }
                    _ => {
                        self.lose(What::Field, How::Dropped, place);
                        Ok(())
                    }
                };
            }
        };
        let look = self.look;
        let shown = Some(shown).filter(|shown| !shown.is_empty());
        let shown = shown.map(|shown| Piece { look, kind: Kind::Text(shown) }).into_iter().collect();
        self.put(Kind::Field(kind, shown))
    }

    /// Ends a paragraph.
    fn end(&mut self, place: usize) -> Result<(), Error> {
        match std::mem::take(&mut self.joint) {
            Joint::Parted | Joint::Hyphen => self.text("-")?,
            _ => {}
        }
        self.to.budget.memory(size_of::<Block>() + size_of::<Line>())?;
        let mut lines = std::mem::take(&mut self.lines);
        lines.push(std::mem::take(&mut self.line));
        let mut pieces = std::mem::take(&mut self.pieces);
        // Lines below blanks alone are a rule. Below common spaces at the end of a line not every program shows them.
        if pieces
            .iter()
            .all(|piece| matches!(&piece.kind, Kind::Text(text) if text.bytes().all(|byte| byte == b' ')))
        {
            for piece in pieces.iter_mut().filter(|piece| piece.look.is_underlined()) {
                if let Kind::Text(text) = &mut piece.kind {
                    self.to.budget.memory(2 * text.len())?;
                    *text = text.replace(' ', "\u{a0}");
                }
            }
        }
        let label = std::mem::take(&mut self.label);
        let tabs = std::mem::take(&mut self.tabs);
        let number = self.style.take();
        let style =
            number.and_then(|n| usize::from(n).checked_sub(0x20)).filter(|&n| n < self.to.parts.styles.len());
        if let Some(number) = number.filter(|_| style.is_none())
            && !std::mem::replace(&mut self.to.unknown_styles[usize::from(number)], true)
        {
            // It is in a file of its own.
            self.lose(What::Style, How::Dropped, place);
        }
        let last = self.look;
        let first = label.first().or(pieces.first()).map_or(last, |piece| piece.look);
        let parts = self.to.parts;
        let stops = parts.tabs.get(self.tab_set).map_or(&[][..], |set| set);
        self.to.budget.work(stops.len().saturating_mul(tabs.len()).saturating_mul(2))?;
        let shape = Shape {
            style: style.map(|n| &parts.styles[n]),
            lines: &lines,
            indents: self.indents.take(),
            heights: self.heights.take(),
            level: self.level,
            is_odd_page: self.page.number % 2 == 1,
            is_empty: pieces.is_empty() && label.is_empty(),
            natural: first.height(&self.to.faces[usize::from(first.font) % self.to.faces.len()]),
            stops,
            tabs: &tabs,
            shift: self.shift,
        };
        self.to.is_mirrored |= shape.is_mirrored();
        let (mut props, is_exact) = shape.props();
        if !is_exact {
            self.lose(What::ParagraphFormat, How::Approximated, place);
        }
        self.to.budget.memory(props.tabs.as_ref().map_or(0, |tabs| size_of_val(&tabs[..])))?;
        props.page_break_before = Some(std::mem::take(&mut self.is_broken));
        if props.tabs.is_none() {
            props.tabs = Some(
                style.map_or_else(Vec::new, |n| self.to.styles[n].paras.tabs.clone().unwrap_or_default()),
            );
        }
        let kind = style.and_then(|n| match parts.styles[n].numbers() {
            1 => Some(NumberKind::Decimal),
            3 => Some(NumberKind::UpperLetter),
            5 => Some(NumberKind::UpperRoman),
            _ => None,
        });
        let level = self.level.take().unwrap_or(0);
        let item = match &label[..] {
            [] => None,
            label => {
                self.to.budget.work(64)?;
                let item = self.to.numbers.item(&letters_of(label), level, kind).filter(|_| self.is_body);
                if item.is_none() {
                    self.lose(What::List, How::Replaced, place);
                }
                item
            }
        };
        if last.is_hidden {
            self.variable(&pieces)?;
        }
        // Not every program shows what is behind the number of an item, and white letters would be nothing without it.
        let look = if label.is_empty() { last } else { first.not_inverse() };
        let mark = self.to.chars(look, style, false);
        let inlines = self.inlines(label, style);
        let label = (!inlines.is_empty()).then_some(Label { inlines, item });
        let pieces = self.indexed(pieces)?;
        let inlines = self.inlines(pieces, style);
        let base = style.map_or_else(Default::default, |n| self.to.styles[n].paras.clone());
        let paragraph = Paragraph {
            style: style.and_then(|n| self.to.styles[n].id),
            props: props.beyond(&base, &indents::plain()),
            label,
            inlines,
            mark,
            ..Paragraph::default()
        };
        if let Some(part) = self.parts.last_mut() {
            part.blocks.push(Block::Paragraph(paragraph));
        }
        self.parts.extend(self.next.take());
        (self.look, self.span, self.is_over) = (Look::default(), None, false);
        (self.x, self.from, self.tab, self.is_line_open) = (0, 0, 9, false);
        Ok(())
    }

    /// Puts a field for the index before each entry of it. Its words stay where they are.
    fn indexed(&mut self, pieces: Vec<Piece>) -> Result<Vec<Piece>, Error> {
        if !pieces.iter().any(|piece| piece.look.is_indexed) {
            return Ok(pieces);
        }
        let mut out: Vec<Piece> = Vec::with_capacity(pieces.len() + 1);
        for entry in pieces.chunk_by(|one, next| one.look.is_indexed == next.look.is_indexed) {
            let text = letters_of(entry);
            if entry[0].look.is_indexed && !text.trim().is_empty() {
                self.to.budget.memory(size_of::<Piece>() + 2 * size_of::<Inline>() + 2 * text.len())?;
                let kind = Kind::Field(FieldKind::Word(format!("XE \"{}\"", escaped(&text))), Vec::new());
                out.push(Piece { look: Look::default(), kind });
            }
            self.to.budget.memory(text.len())?;
            out.extend_from_slice(entry);
        }
        Ok(out)
    }

    /// A hidden paragraph may say what stands for a name from here on: "var1=text".
    fn variable(&mut self, pieces: &[Piece]) -> Result<(), Error> {
        let Some(Piece { kind: Kind::Text(first), .. }) = pieces.first() else { return Ok(()) };
        if !first.starts_with("var") {
            return Ok(());
        }
        let text = letters_of(pieces);
        self.to.budget.memory(2 * text.len())?;
        if let Some((number, text)) = text["var".len()..].split_once('=')
            && let Ok(number) = number.parse()
        {
            let variables: &mut BTreeMap<u16, Variable> = &mut self.to.variables;
            let has_more = variables.get(&number).is_some_and(|known| known.has_more || known.text != text);
            variables.insert(number, Variable { text: text.to_owned(), has_more });
        }
        Ok(())
    }

    fn inlines(&mut self, pieces: Vec<Piece>, style: Option<usize>) -> Vec<Inline> {
        let mut inlines = Vec::with_capacity(pieces.len());
        for Piece { look, kind } in pieces {
            let kind = match kind {
                Kind::Text(text) => InlineKind::Text(text),
                Kind::Tab => InlineKind::Tab,
                Kind::Break(kind) => InlineKind::Break(kind),
                Kind::Field(kind, shown) => {
                    InlineKind::Field(Field { kind, result: self.inlines(shown, style) })
                }
                Kind::Place(name) => {
                    inlines.push(Inline::new(InlineKind::Bookmark(Bookmark::Start(name.clone()))));
                    inlines.push(Inline::new(InlineKind::Bookmark(Bookmark::End(name))));
                    continue;
                }
            };
            let is_text = matches!(kind, InlineKind::Text(_));
            let props: CharProps = self.to.chars(look, style, is_text);
            inlines.push(Inline { props, ..Inline::new(kind) });
        }
        inlines
    }
}

/// What a name stands for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Variable {
    pub text: String,
    /// Whether it stood for something else before.
    pub has_more: bool,
}

/// What the program fills in, behind the sign for it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Filled {
    Page,
    Pages,
    Day,
    Month,
    Year,
    Variable(u16),
}

impl Filled {
    /// What it is, and how long its name is.
    fn of(name: &[u8]) -> Option<(Filled, usize)> {
        const NAMES: [(&[u8], Filled); 5] = [
            (b"##", Filled::Page),
            (b"#X", Filled::Pages),
            (b"t", Filled::Day),
            (b"mo", Filled::Month),
            (b"jhr", Filled::Year),
        ];
        if let Some(rest) = name.strip_prefix(b"var") {
            let len = rest.iter().take(4).take_while(|byte| byte.is_ascii_digit()).count();
            let number = std::str::from_utf8(&rest[..len]).ok()?.parse().ok()?;
            return Some((Filled::Variable(number), 3 + len));
        }
        let (known, what) = NAMES.into_iter().find(|(known, _)| name.starts_with(known))?;
        let is_whole = known[0] == b'#' || !name.get(known.len()).is_some_and(u8::is_ascii_alphabetic);
        is_whole.then_some((what, known.len()))
    }
}

fn place_name(number: u32) -> String {
    format!("place_{number}")
}

fn letters_of(pieces: &[Piece]) -> String {
    let one = |piece: &Piece| match &piece.kind {
        Kind::Text(text) => text.clone(),
        Kind::Tab => "\t".to_owned(),
        _ => String::new(),
    };
    pieces.iter().map(one).collect()
}

/// Text between the quotes of a field.
fn escaped(text: &str) -> String {
    let mut out = String::new();
    for c in text.trim().chars().filter(|&c| c != '\u{ad}') {
        if matches!(c, '"' | '\\' | ':') {
            out.push('\\');
        }
        out.push(if c == '\t' { ' ' } else { c });
    }
    out
}

/// Whether there is no space between a line with this at its end and the next one: it has one itself, or was parted behind a hyphen
/// or a stroke. Behind a hyphen that stands for the rest of a word there is one, also where the file does not say it: "Vor- und
/// Nachname".
fn ends_line(text: &str, next: &[u8]) -> bool {
    let mut letters = text.chars().rev();
    match letters.next() {
        None | Some(' ' | '\u{a0}') => true,
        Some('-') if [&b"und "[..], b"oder ", b"bzw"].iter().any(|word| next.starts_with(word)) => false,
        Some('-' | '/') => letters.next().is_some_and(|before| before != ' '),
        _ => false,
    }
}

/// What a word was before its hyphen: German words with "ck" were parted as "k-k", mostly before "e" or "i". So are some that were
/// made of two, such as "Grafikkarte", but those have other letters there.
fn unpart(text: &mut String, next: &[u8]) {
    let is_likely = matches!(next, [b'k', b'e' | b'i', ..]) && !text.ends_with("fik");
    let is_print = next.starts_with(b"ka") && text.ends_with("ruk");
    if (is_likely || is_print) && text.ends_with('k') && !text.ends_with("ck") {
        text.pop();
        text.push('c');
    }
}

/// A letter with a sign over it.
fn both(letter: char, sign: char) -> Option<char> {
    let known = match sign {
        '^' => "aâeêiîoôuûAÂEÊIÎOÔUÛ",
        '`' => "aàeèiìoòuùAÀEÈIÌOÒUÙ",
        '´' | '\'' => "aáeéiíoóuúAÁEÉIÍOÓUÚ",
        '"' | '¨' => "aäeëiïoöuüAÄEËIÏOÖUÜ",
        '~' => "aãnñoõAÃNÑOÕ",
        '/' => "oøOØ=≠",
        _ => return None,
    };
    let mut pairs = known.chars();
    while let (Some(plain), Some(both)) = (pairs.next(), pairs.next()) {
        if plain == letter {
            return Some(both);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_that_are_filled_in() {
        assert_eq!(Filled::of(b"##/"), Some((Filled::Page, 2)));
        assert_eq!(Filled::of(b"t.`mo"), Some((Filled::Day, 1)));
        assert_eq!(Filled::of(b"tue"), None);
        assert_eq!(Filled::of(b"var12x"), Some((Filled::Variable(12), 5)));
        assert_eq!(Filled::of(b"var"), None);
        assert_eq!(Filled::of(b""), None);
    }

    #[test]
    fn words_over_two_lines() {
        let whole = |text: &str, next: &[u8]| {
            let mut text = text.to_owned();
            unpart(&mut text, next);
            text
        };
        assert_eq!(whole("Druk", b"ker"), "Druc");
        assert_eq!(whole("Druk", b"kausgabe"), "Druc");
        assert_eq!(whole("Ak", b"kord"), "Ak");
        assert_eq!(whole("Grafik", b"karte"), "Grafik");
        assert_eq!(whole("Block", b"kom"), "Block");
        assert_eq!(whole("Zeilen", b"ende"), "Zeilen");
        assert!(ends_line("E-", b"Mail") && ends_line("X/", b"Y") && ends_line("a ", b"b"));
        assert!(!ends_line("Vor-", b"und Nachname") && !ends_line("a -", b"b") && !ends_line("Wort", b"b"));
    }

    #[test]
    fn letters_over_letters() {
        assert_eq!(both('e', '^'), Some('ê'));
        assert_eq!(both('A', 'B'), None);
    }
}
