//! From a file of WordPerfect 4 to a document.

mod place;

use std::rc::Rc;
use std::sync::Arc;

use docmeleon_core::{Error, How, Limits, Losses, Place as Where, What};
use docmeleon_packing::charset;
use docmeleon_text::*;

use super::codes::{Code, codes};
use super::file::File;
use crate::build::pages::{self, Band, MarginCounts};
use crate::build::state::{BaseFont, Ruler, State};
use crate::build::story::{Columns as Defined, Edges, Jump, Kind, Story};
use crate::build::{Builder, not_with_next};
use place::Place;

/// The set of characters of DOS in America.
const DOS: u16 = 437;

/// What DOS shows for the characters below 0x20.
const SIGNS: [char; 32] = [
    '\u{a0}', '☺', '☻', '♥', '♦', '♣', '♠', '•', '◘', '○', '◙', '♂', '♀', '♪', '♫', '☼', '►', '◄', '↕', '‼',
    '¶', '§', '▬', '↨', '↑', '↓', '→', '←', '∟', '↔', '▲', '▼',
];

/// A character of the set of DOS.
fn character(byte: u8) -> String {
    match byte {
        0..0x20 => SIGNS[usize::from(byte)].to_string(),
        0x7f => "⌂".to_owned(),
        _ => charset::decode(DOS, &[byte]).into_owned(),
    }
}

/// What accents are on top of a letter.
const ACCENTS: [(char, &str); 6] = [
    ('`', "\u{300}"),
    ('\'', "\u{301}"),
    ('^', "\u{302}"),
    ('~', "\u{303}"),
    ('"', "\u{308}"),
    (',', "\u{327}"),
];

/// How high a line is with six in an inch, and half a one: the unit of places on the page.
const LINE: i32 = 200;
const HALF_LINE: i32 = LINE / 2;
/// The room that a header has below it, which is in what a file says of its height.
const APART: i32 = LINE;

/// Reads the document in a file, and says what of it the document does not have.
pub fn read(file: &File<'_>, limits: &Limits) -> Result<(Document, Losses), Error> {
    let text = file.text();
    let first = Place::new(place::paper(text));
    let mut state = State::new(BaseFont::new(None, 0, 0), Ruler::plain(false));
    // Lines are a sixth of an inch high, whatever is in them.
    state.height = LINE as u16;
    first.tell(&mut state);
    let mut reader = Reader {
        first: first.clone(),
        now: first,
        form: Form { lines: 66, text: 108, top: 12 },
        out: Builder::new(state, limits),
    };
    reader.document(text)?;
    Ok((reader.out.document, reader.out.losses))
}

/// How a page is divided, as the codes say it: its length in lines, and in half lines how much of it is text, and what is above that.
#[derive(Clone, Copy, Debug)]
struct Form {
    lines: u8,
    text: u8,
    top: u8,
}

struct Reader {
    /// What holds before the text starts, and where notes and headers start with.
    first: Place,
    /// What holds in the text that is being read.
    now: Place,
    form: Form,
    out: Builder,
}

/// A number of two bytes with seven bits each, the higher one first.
fn number(data: &[u8], at: usize) -> u32 {
    let byte = |at: usize| u32::from(data.get(at).copied().unwrap_or(0) & 0x7f);
    byte(at) << 7 | byte(at + 1)
}

impl Reader {
    fn document(&mut self, text: &[u8]) -> Result<(), Error> {
        let mut story = Story::new(Kind::Main, self.out.first.clone(), None);
        // What holds before the first letter holds for the document.
        for (_, code) in codes(text) {
            self.out.budget.work(1 + code.len())?;
            let is_of_page = matches!(code, Code::Long(0xc5..=0xc8 | 0xce..=0xd1 | 0xdb, _));
            if !is_of_page && !self.now.change(code, &mut story.state) {
                break;
            }
        }
        self.first = self.now.clone();
        self.out.first = story.state.clone();
        self.out.document.default_chars = self.out.first.chars();
        self.out.document.default_paras = self.out.first.paras();
        self.out.edges = self.most_margins(text);
        story.dress = None;

        self.pages();
        self.text(text, &mut story, 0)?;
        self.out.finish(&mut story)?;
        self.out.end(story.blocks)
    }

    /// The margins that most letters have.
    fn most_margins(&self, text: &[u8]) -> [i32; 2] {
        let mut counts = MarginCounts::default();
        let (mut place, mut state) = (self.first.clone(), self.out.first.clone());
        for (_, code) in codes(text) {
            match code {
                Code::Letters(letters) => counts.add(state.margins, letters.len()),
                // Letters that ASCII does not have, and the hyphen.
                Code::Single(0xa9) | Code::Long(0xe1, _) => counts.add(state.margins, 1),
                Code::Long(0xc0 | 0xcb, _) => {
                    place.change(code, &mut state);
                }
                _ => {}
            }
        }
        counts.most().unwrap_or(self.out.first.margins)
    }

    /// Reads codes into a text.
    fn text(&mut self, text: &[u8], story: &mut Story, depth: usize) -> Result<(), Error> {
        self.out.budget.depth(depth)?;
        for (_, code) in codes(text) {
            self.out.budget.work(1 + code.len())?;
            match code {
                _ if self.now.change(code, &mut story.state) => story.dress = None,
                Code::Letters(letters) => {
                    // They are ASCII.
                    self.letters(std::str::from_utf8(letters).unwrap_or_default(), story)?;
                }
                Code::Single(byte) => {
                    self.single(byte, story)?;
                    // A page ends here by itself: at a line, a paragraph, a hyphen or the last of the columns.
                    if matches!(byte, 0x0b | 0x8c | 0xab | 0xae | 0xb0) && story.kind == Kind::Main {
                        self.out.pages.flow();
                    }
                }
                Code::Long(code, data) => self.long(code, data, story, depth)?,
                Code::Stray(0) => {}
                Code::Stray(_) => self.out.lose(What::Damage, How::Dropped),
            }
        }
        Ok(())
    }

    /// Reads a text that stands by itself, such as that of a note.
    fn story(&mut self, text: &[u8], kind: Kind, depth: usize) -> Result<Vec<Block>, Error> {
        let mut story = Story::new(kind, self.out.first.clone(), None);
        let before = std::mem::replace(&mut self.now, self.first.clone());
        self.text(text, &mut story, depth + 1)?;
        self.now = before;
        self.out.finish(&mut story)?;
        Ok(story.blocks)
    }

    // Where the text is in its line. Each letter is as wide as another, so that this is known.

    /// The place where the next letter comes.
    fn at(&self, story: &Story) -> i32 {
        let margin = || self.out.room(story, &story.state).margins[0];
        self.now.at.unwrap_or_else(|| {
            let start = story.open.start.filter(|_| story.open.lines == 0);
            start.or(story.open.left).unwrap_or_else(margin)
        })
    }

    fn letters(&mut self, letters: &str, story: &mut Story) -> Result<(), Error> {
        let mut letters = letters;
        if std::mem::take(&mut self.now.is_on_top)
            && let Some(next) = letters.chars().next()
        {
            let was_letter = matches!(story.open.inlines.last(), Some(Inline { kind: InlineKind::Text(text), .. })
                if text.ends_with(char::is_alphabetic));
            if was_letter && let Some((_, mark)) = ACCENTS.iter().find(|(sign, _)| *sign == next) {
                self.out.letters(story, mark)?;
                letters = &letters[next.len_utf8()..];
            } else {
                self.out.lose(What::Character, How::Approximated);
            }
        }
        if let Some(first) = letters.chars().next().filter(|_| self.now.raised_next.is_some()) {
            // Only the next character is above or below the line.
            let (this, rest) = letters.split_at(first.len_utf8());
            let was = self.raise(story);
            self.out.letters(story, this)?;
            (story.state.attributes, story.dress) = (was, None);
            self.now.at = Some(self.at(story).saturating_add(self.now.columns(1)));
            letters = rest;
        }
        if letters.is_empty() {
            return Ok(());
        }
        let place = self.at(story);
        self.out.letters(story, letters)?;
        self.now.at = Some(place.saturating_add(self.now.columns(letters.chars().count())));
        Ok(())
    }

    /// Puts a number that the program works out.
    fn number(&mut self, kind: InlineKind, story: &mut Story) -> Result<(), Error> {
        story.open.has_text = true;
        let was = self.raise(story);
        self.out.put(story, kind)?;
        (story.state.attributes, story.dress) = (was, None);
        self.now.at = Some(self.at(story).saturating_add(self.now.columns(1)));
        Ok(())
    }

    /// What comes next is above or below its line, if a code said so. It gives the attributes that hold after that.
    fn raise(&mut self, story: &mut Story) -> u16 {
        let was = story.state.attributes;
        if let Some(position) = self.now.raised_next.take() {
            story.state.attributes |= position;
            story.dress = None;
        }
        was
    }

    fn jump(&mut self, jump: Jump, story: &mut Story) -> Result<(), Error> {
        self.out.jump(jump, story)?;
        self.now.at = Some(jump.target);
        Ok(())
    }

    fn end_line(&mut self, story: &mut Story) {
        story.open.end_line();
        self.now.at = None;
    }

    // The codes.

    fn single(&mut self, byte: u8, story: &mut Story) -> Result<(), Error> {
        match byte {
            // Both are written for it in headers.
            0x02 | 0x0e if story.kind == Kind::Other => self.number(pages::number().kind, story)?,
            b'\t' | 0x89 => {
                let place = self.at(story);
                let target = story.state.ruler.after(0, place);
                let stop = story.state.ruler.stop_at(0, target);
                let (kind, leader) = stop.map_or_else(Default::default, |stop| (stop.kind, stop.leader));
                self.jump(Jump { at: 0, kind, target, leader, is_between: false }, story)?;
            }
            b'\n' | 0x8c => {
                self.out.close(story)?;
                story.is_new_line = true;
                self.now.at = None;
            }
            0x0b | b'\r' => {
                self.out.soft_return(story)?;
                self.now.at = None;
            }
            0x0c => {
                self.out.hard_page(story)?;
                self.now.at = None;
            }
            0x86 => self.out.lose(What::Section, How::Dropped),
            0x87 => self.out.columns_on(story)?,
            0x88 | 0xaf | 0xb0 => {
                self.out.columns_off(story)?;
                self.now.at = None;
            }
            0x8d if story.kind == Kind::Note => self.number(InlineKind::NoteNumber, story)?,
            0x90 => self.out.lose(What::Revision, How::Dropped),
            0x96 => self.out.lose(What::CharacterFormat, How::Dropped),
            0x99 => self.now.is_on_top = true,
            0xa0 => self.letters("\u{a0}", story)?,
            0xa9 => self.letters("-", story)?,
            0xac => self.out.letters(story, "\u{ad}")?,
            0xaa | 0xab | 0xad | 0xae => {
                // At the end of a line or a page, that are ends of a line by themselves.
                self.letters(if byte < 0xac { "-" } else { "\u{ad}" }, story)?;
                self.end_line(story);
            }
            // Half a line up or down.
            0xbe | 0xbf => {
                let by = if byte == 0xbe { 1 } else { -1 };
                self.now.raised = self.now.raised.saturating_add(by);
                self.now.raise(&mut story.state);
                story.dress = None;
                self.out.lose(What::CharacterFormat, How::Approximated);
            }
            // Codes for merging, and for working out numbers.
            0x01..0x20 | 0xa1..=0xa7 | 0xb1 => self.out.lose(What::Field, How::Dropped),
            // The ends of text in the middle and at the right, marks for the program itself, and hyphenation.
            _ => {}
        }
        Ok(())
    }

    fn long(&mut self, code: u8, data: &[u8], story: &mut Story, depth: usize) -> Result<(), Error> {
        let byte = |at: usize| data.get(at).copied().unwrap_or(0);
        let is_page = story.kind == Kind::Main;
        match code {
            // Back to the left.
            0xc2 => {
                if story.open.has_text {
                    self.out.lose(What::ParagraphFormat, How::Dropped);
                    return Ok(());
                }
                let place = self.at(story);
                let to = match byte(0) {
                    // It says nothing, and WordPerfect finds out itself.
                    0 => story.state.ruler.before(0, place),
                    count => (place - self.now.columns(count.into())).max(0),
                };
                self.out.begin(story)?;
                story.open.clear_start();
                story.open.start = Some(to);
                self.now.at = None;
            }
            0xc3 => {
                let is_between = byte(0) == 0;
                let margins = self.out.room(story, &story.state).margins;
                let middle = if is_between { (margins[0] + margins[1]) / 2 } else { self.at(story) };
                let leader = TabLeader::None;
                self.jump(Jump { at: 0, kind: TabKind::Center, target: middle, leader, is_between }, story)?;
            }
            0xc4 => {
                let leader = if byte(0) & 0x80 != 0 { TabLeader::Dots } else { TabLeader::None };
                let is_between = byte(0) & 0x7f == b'\n';
                let (kind, target) = if is_between {
                    (TabKind::Right, self.out.room(story, &story.state).margins[1])
                } else {
                    if !matches!(byte(0) & 0x7f, b'.' | b',') {
                        self.out.lose(What::ParagraphFormat, How::Approximated);
                    }
                    (TabKind::Decimal, story.state.ruler.after(0, self.at(story)))
                };
                self.jump(Jump { at: 0, kind, target, leader, is_between }, story)?;
            }
            0xc6 if is_page => self.out.pages.next.number = Some(byte(1)).filter(|&n| n <= 8).unwrap_or(0),
            0xc7 if is_page => {
                let number = u32::from(byte(2)) << 8 | u32::from(byte(3));
                self.out.pages.number = Some(number & 0x7fff);
                let is_roman = number & 0x8000 != 0;
                self.out.pages.next.numbers =
                    if is_roman { NumberKind::LowerRoman } else { NumberKind::Decimal };
            }
            0xc8 if is_page => self.out.lose(What::Header, How::Approximated),
            // So many lines from here on stay on one page.
            0xca => story.is_held = byte(0) > 0,
            // The rest of the paragraph starts further in, and with the second one it ends less far too.
            0xcc | 0xe0 => {
                let place = self.at(story);
                let next = || story.state.ruler.after(0, place);
                let from = story.open.left.unwrap_or_else(|| self.out.room(story, &story.state).margins[0]);
                let target = match (code, byte(0), byte(1)) {
                    (0xcc, _, 0) | (_, 0, 0) => next(),
                    (0xcc, _, to) | (_, 1.., to) => self.now.place(to.into()).max(from),
                    (_, 0, by) => from.saturating_add(self.now.columns(by.into())),
                };
                self.out.begin(story)?;
                if code == 0xe0 {
                    story.open.right = story.open.right.saturating_add((target - from).max(0));
                }
                self.out.indent(target, TabLeader::None, story)?;
                self.now.at = Some(target);
            }
            0xce if is_page => {
                self.form.top = byte(1);
                self.pages();
            }
            0xd0 if is_page => {
                self.form = Form { lines: byte(2), text: byte(3), ..self.form };
                self.pages();
            }
            0xcf if is_page => {
                // In the middle of a page it does nothing.
                if self.out.pages.is_fresh() {
                    self.out.pages.kept_away |= kept_away(byte(0));
                }
            }
            0xd1 if is_page => self.band(data, depth)?,
            0xd2 | 0xe2 => self.note(code, data, story, depth)?,
            // Text at a place of its own.
            0xd4 => self.out.lose(What::ParagraphFormat, How::Dropped),
            0xd7 | 0xe9 => self.out.lose(What::Field, How::Dropped),
            0xdb | 0xdf => self.out.lose(What::Own, How::Dropped),
            0xdd => story.columns = self.columns(&data[data.len() / 2..]).map(Rc::new),
            0xf3 => story.columns = self.columns(&data[data.len() / 2..]).map(Rc::new),
            0xe1 => self.letters(&character(byte(0)), story)?,
            0xe3 => self.options(&data[data.len() / 2..]),
            0xe4 | 0xd3 => {
                // The older code has one byte.
                let start = if code == 0xe4 { number(data, 2) } else { byte(1).into() };
                if self.has_notes() {
                    self.out.lose(What::Note, How::Approximated);
                } else {
                    self.out.document.footnotes.start = start;
                }
            }
            0xe6 | 0xef => {
                let size = if code == 0xef { 2 } else { 1 };
                let numbers = data.get(2..).unwrap_or_default().chunks(size).map(|bytes| {
                    bytes.iter().rev().fold(0u32, |number, &byte| number << 8 | u32::from(byte))
                });
                let shown = outline_number(byte(0) & 7, byte(1), &numbers.collect::<Vec<_>>());
                self.out.lose(What::List, How::Replaced);
                self.letters(&shown, story)?;
            }
            // Marks for a table of contents, a list, an index or a reference.
            0xe7 | 0xea | 0xed => self.out.lose(What::Bookmark, How::Dropped),
            0xeb => {
                let format = data.split(|&byte| byte == 0).next().unwrap_or_default();
                let is_date = format.iter().any(|byte| (b'1'..=b'6').contains(byte));
                let kind = if is_date || format.is_empty() { FieldKind::Date } else { FieldKind::Time };
                story.open.has_text = true;
                self.out.put(story, InlineKind::Field(Field { kind, result: Vec::new() }))?;
            }
            0xec => {
                story.state.is_block = byte(0) == 0;
                if byte(0) != 0 && story.open.state.is_none() {
                    // What comes next is not with the last one.
                    not_with_next(story.blocks.last_mut().map(std::slice::from_mut).unwrap_or_default());
                }
            }
            0xf0 if byte(2) & 0x80 != 0 => self.out.lose(What::Section, How::Dropped),
            0xf2 => self.comment(data)?,
            0xf5 => self.out.lose(What::Picture, How::Dropped),
            // What stands here in a line, and what if a word breaks here.
            0xf6 if byte(1) > 0 => self.letters(&character(byte(1)), story)?,
            0xf7 => self.out.lose(What::ParagraphFormat, How::Dropped),
            // The end of an indent, that comes with the end of the paragraph; what WordPerfect worked out itself.
            _ => {}
        }
        Ok(())
    }

    /// Takes over how the page is divided.
    fn pages(&mut self) {
        let Form { lines, text, top } = self.form;
        let next = &mut self.out.pages.next;
        let height = i32::from(if lines == 0 { 66 } else { lines }) * LINE;
        next.paper = [self.now.paper, height];
        next.top = i32::from(top) * HALF_LINE;
        next.bottom = (height - next.top - i32::from(text) * HALF_LINE).max(0);
    }

    /// Whether there is a note, so that what a code says of their numbers does not hold for all.
    fn has_notes(&self) -> bool {
        !self.out.document.notes.is_empty()
    }

    fn band(&mut self, data: &[u8], depth: usize) -> Result<(), Error> {
        let Some((_, rest)) = data.split_at_checked(6) else { return Ok(()) };
        // The text ends with a byte more, the number of half lines, and what it is.
        let Some((text, &[_, height, kind])) = rest.split_last_chunk::<3>() else { return Ok(()) };
        let pages = kind >> 2 & 7;
        let blocks = if pages == 0 { Vec::new() } else { self.story(text, Kind::Other, depth)? };
        let height = (i32::from(height) * HALF_LINE - APART).max(0);
        let band = (!pages::is_blank(&blocks)).then(|| Band::new(pages, height, blocks));
        self.out.pages.next.bands[usize::from(kind & 3)] = band;
        Ok(())
    }

    fn note(&mut self, code: u8, data: &[u8], story: &mut Story, depth: usize) -> Result<(), Error> {
        if story.kind == Kind::Note {
            self.out.lose(What::Note, How::Dropped);
            return Ok(());
        }
        // Before the text come its margins, and before those a byte that has all its bits.
        let from = if code == 0xe2 { 6 } else { 2 };
        let start = data.iter().skip(from).position(|&byte| byte == 0xff).map(|at| from + at + 3);
        let text = start.and_then(|start| data.get(start..)).unwrap_or_default();
        let flags = if code == 0xe2 { data.first().copied().unwrap_or(0) } else { 0 };
        let kind = if flags & 2 == 0 { NoteKind::Footnote } else { NoteKind::Endnote };
        let blocks = self.story(text, Kind::Note, depth)?;
        self.out.note(kind, blocks, story)?;
        if flags & 1 != 0
            && let Some(note) = self.out.document.notes.last_mut()
        {
            // Not a number, but so many times this character.
            let (count, sign) = (data.get(1).copied().unwrap_or(1), data.get(2).copied().unwrap_or(b'*'));
            let sign = if (b'!'..=b'~').contains(&sign) { char::from(sign) } else { '*' };
            let mark: String = std::iter::repeat_n(sign, count.clamp(1, 16).into()).collect();
            note.mark = Some(Arc::from(mark));
        }
        Ok(())
    }

    /// How notes are numbered.
    fn options(&mut self, data: &[u8]) {
        let flags = data.get(3).copied().unwrap_or(0);
        if self.has_notes() {
            self.out.lose(What::Note, How::Approximated);
            return;
        }
        let kind = |bits: u8| match bits & 3 {
            1 => NumberKind::Signs,
            2 => NumberKind::LowerLetter,
            _ => NumberKind::Decimal,
        };
        let document = &mut self.out.document;
        (document.footnotes.kind, document.endnotes.kind) = (kind(flags >> 1), kind(flags >> 3));
        document.footnotes.again = if flags & 1 != 0 { NumbersAgain::Page } else { NumbersAgain::Never };
    }

    /// The columns that a code defines, if there are.
    fn columns(&self, data: &[u8]) -> Option<Defined> {
        let kind = *data.first()?;
        let edges = data[1..].as_chunks::<2>().0.iter().take(usize::from(kind & 0x7f).min(24));
        let edges: Vec<Edges> =
            edges.map(|&[left, right]| [left, right].map(|column| self.now.place(column.into()))).collect();
        // Each is at the right of the one before.
        let is_right = edges.iter().all(|column| column[0] < column[1])
            && edges.windows(2).all(|pair| pair[0][1] <= pair[1][0]);
        (is_right && !edges.is_empty()).then_some(Defined {
            edges,
            is_parallel: kind & 0x80 != 0,
            is_kept: false,
        })
    }

    /// A comment, or the summary: the date, the author, the typist and a comment, each on a line.
    fn comment(&mut self, data: &[u8]) -> Result<(), Error> {
        if data.first().is_none_or(|flags| flags & 1 == 0) {
            self.out.lose(What::Comment, How::Dropped);
            return Ok(());
        }
        let mut texts = vec![String::new()];
        for (_, code) in codes(data.get(4..).unwrap_or_default()) {
            if code == Code::Single(b'\n') && texts.len() < 4 {
                texts.push(String::new());
                continue;
            }
            let Some(text) = texts.last_mut() else { continue };
            match code {
                Code::Letters(letters) => text.push_str(&String::from_utf8_lossy(letters)),
                Code::Long(0xe1, data) => data.iter().for_each(|&byte| text.push_str(&character(byte))),
                Code::Single(b'\n') => text.push('\n'),
                Code::Single(b'\r') => text.push(' '),
                Code::Single(0xa9) => text.push('-'),
                _ => {}
            }
        }
        self.out.budget.memory(texts.iter().map(String::len).sum())?;
        texts.resize_with(4, String::new);
        let [date, author, typist, comment] = &mut texts[..] else { return Ok(()) };
        for rest in [date, typist] {
            if !rest.trim().is_empty() {
                self.out.losses.add(What::Info, How::Dropped, Where::Document);
            }
        }
        let some = |text: &mut String| Some(text.trim()).filter(|text| !text.is_empty()).map(str::to_owned);
        (self.out.document.info.author, self.out.document.info.comment) = (some(author), some(comment));
        Ok(())
    }
}

/// What is kept from a page, in the bits that [`pages`] has for it.
fn kept_away(bits: u8) -> u8 {
    const ALL: u8 = 0b11_1101;
    // The number; the number goes to the middle below; both headers; header A and B, footer A and B.
    let of: [u8; 8] = [ALL, 1, 2, 0b1100, 1 << 2, 1 << 3, 1 << 4, 1 << 5];
    of.iter().enumerate().filter(|(i, _)| bits >> i & 1 != 0).fold(0, |all, (_, bits)| all | bits)
}

/// The number of a paragraph as WordPerfect shows it. It is one more than the last one of its level.
fn outline_number(level: u8, shape: u8, before: &[u32]) -> String {
    let of = |level: usize| before.get(level).copied().unwrap_or(0);
    let level = usize::from(level);
    let number = of(level).saturating_add(1);
    let kind = match shape & 15 {
        0 => NumberKind::UpperRoman,
        1 => NumberKind::LowerRoman,
        2 => NumberKind::UpperLetter,
        3 => NumberKind::LowerLetter,
        _ => NumberKind::Decimal,
    };
    let mut shown = String::new();
    if shape & 15 == 5 {
        for above in 0..level {
            shown += &format!("{}.", of(above));
        }
    }
    shown += &kind.show(number, None);
    match shape >> 4 {
        1 => shown + ".",
        2 => shown + ")",
        3 => format!("({shown})"),
        _ => shown,
    }
}
