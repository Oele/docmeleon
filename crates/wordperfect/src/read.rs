//! From a WordPerfect file to a document.

mod fonts;
mod state;
mod styles;
mod table;

use std::rc::Rc;

use docmeleon_core::{Color, Error, How, Limits, Losses, Place as Where, Rgb, What};
use docmeleon_packing::wordperfect::{Version, combining, text_of};
use docmeleon_text::*;

use crate::build::lies::{Lies, ONE};
use crate::build::pages::{self, Band, MarginCounts};
use crate::build::state::{HALF_INCH, REDLINE, Ruler, State, length};
use crate::build::story::{Along, Columns as Defined, Edges, Jump, Kind, Rule, Story};
use crate::build::table::{Definition, Frame, TableFrame};
use crate::build::{Builder, not_with_next};
use crate::codes::{Code, codes};
use crate::file::{File, Parts, Version as Of};
use crate::packets::before_zero;
use fonts::Fonts;

/// Reads the document in a file, and says what of it the document does not have.
pub fn read(file: &File<'_>, limits: &Limits) -> Result<(Document, Losses), Error> {
    let parts = file.parts(limits)?;
    let fonts = Fonts::new(&parts, file.version());
    let first = State::new(fonts.initial(&parts), Ruler::plain(file.version() == Of::V51));
    let mut reader =
        Reader { parts: &parts, fonts, definition: None, outline: None, out: Builder::new(first, limits) };
    for _ in 0..parts.damaged {
        reader.out.losses.add(What::Damage, How::Dropped, Where::Document);
    }
    let first = reader.out.first.font.clone();
    reader.out.know_font(first.name.as_ref(), reader.fonts.family(first.name.as_ref()))?;
    reader.document()?;
    Ok((reader.out.document, reader.out.losses))
}

struct Reader<'p> {
    parts: &'p Parts<'p>,
    fonts: Fonts<'p>,
    /// The last table that was defined.
    definition: Option<Rc<Definition>>,
    /// The last definition of numbers of paragraphs.
    outline: Option<styles::Levels>,
    out: Builder,
}

fn word(data: &[u8], at: usize) -> Option<u16> {
    data.get(at..at + 2).map(|b| u16::from_le_bytes([b[0], b[1]]))
}

fn number(data: &[u8], at: usize) -> i32 {
    word(data, at).map_or(0, i32::from)
}

/// A line that is drawn from left to right on the line of the text. There is no place for one that is elsewhere on the page.
fn rule(data: &[u8]) -> Option<Rule> {
    let (&down, &across, &shade) = (data.get(2)?, data.get(3)?, data.get(32)?);
    let (long, thick, at) = (number(data, 4), number(data, 6), number(data, 8));
    let along = match across & 7 {
        0 => Along::Part(Alignment::Left, long),
        1 => Along::Part(Alignment::Right, long),
        2 => Along::Part(Alignment::Center, long),
        3 => Along::All,
        _ => Along::Places([at, at + long]),
    };
    if down >> 2 & 7 != 0 || thick == 0 || long == 0 && !matches!(along, Along::All) {
        return None;
    }
    // So much of it is black, in percents.
    let grey = ((100 - u16::from(shade.min(100))) * 255 / 100) as u8;
    let color = if grey == 0 { Color::Auto } else { Color::Rgb(Rgb::from_bytes([grey; 3])) };
    Some(Rule { look: Border { kind: BorderKind::Single, width: length(thick), color }, along })
}

impl Reader<'_> {
    fn document(&mut self) -> Result<(), Error> {
        let parts = self.parts;
        let mut story = Story::new(Kind::Main, self.out.first.clone(), None);
        // The codes before the text are read as if they were its start, and only their codes count.
        self.out.edges = self.out.first.margins;
        self.out.document.default_chars = self.out.first.chars();
        self.out.document.default_paras = self.out.first.paras();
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
            ..Story::new(Kind::Main, self.out.first.clone(), None)
        };
        // What is on one page from the start on is so in the text, and not in headers or notes.
        self.out.first = State { is_block: false, ..story.state.clone() };
        self.out.document.default_chars = self.out.first.chars();
        self.out.document.default_paras = self.out.first.paras();
        self.out.edges = self.most_margins();

        self.text(&parts.text, &mut story, 0)?;
        self.out.finish(&mut story)?;
        self.out.end(story.blocks)?;
        self.info();
        Ok(())
    }

    /// The margins that most letters have. Those of a table or of columns are not among them.
    fn most_margins(&mut self) -> [i32; 2] {
        let mut counts = MarginCounts::default();
        let mut now = self.out.first.margins;
        for (_, code) in codes(&self.parts.text) {
            match code {
                Code::Letters(letters) => counts.add(now, letters.len()),
                // Letters that ASCII does not have, and the hyphen.
                Code::Single(0xa9) | Code::Fixed(0xc0, _) => counts.add(now, 1),
                Code::Group(0xd0, 1, data) if data.len() >= 8 => now = [number(data, 4), number(data, 6)],
                _ => {}
            }
        }
        counts.most().unwrap_or(self.out.first.margins)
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
                        None => self.out.losses.add(What::Character, How::Dropped, Where::Document),
                    },
                    Code::Single(0x0a | 0x0d) => out.push('\n'),
                    Code::Single(0xa0) => out.push('\u{a0}'),
                    Code::Single(0xa9) => out.push('-'),
                    _ => {}
                }
            }
            Some(out).filter(|out| !out.is_empty())
        };
        self.out.document.info = Info {
            title: text(summary.name),
            subject: text(summary.subject),
            author: text(summary.author),
            keywords: text(summary.keywords),
            comment: text(summary.remarks),
        };
        for rest in [summary.date, summary.kind, summary.typist, summary.account] {
            if !rest.is_empty() {
                self.out.losses.add(What::Info, How::Dropped, Where::Document);
            }
        }
    }

    /// Reads codes into a text.
    fn text(&mut self, text: &[u8], story: &mut Story, depth: usize) -> Result<(), Error> {
        self.out.budget.depth(depth)?;
        for (_, code) in codes(text) {
            self.out.budget.work(1 + code.len())?;
            self.code(code, story, depth)?;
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
        let mut story = Story::new(kind, self.out.first.clone(), edges);
        self.text(text, &mut story, depth + 1)?;
        self.out.finish(&mut story)?;
        Ok(story.blocks)
    }

    fn code(&mut self, code: Code<'_>, story: &mut Story, depth: usize) -> Result<(), Error> {
        match code {
            Code::Letters(letters) => {
                // They are ASCII.
                self.out.letters(story, std::str::from_utf8(letters).unwrap_or_default())
            }
            Code::Single(byte) => {
                self.single(byte, story)?;
                // A page ends here by itself: at a line, a paragraph, a hyphen or the last of the columns.
                if matches!(byte, 0x0b | 0x8c | 0x91 | 0x92 | 0x95 | 0xab | 0xae | 0xb0)
                    && story.kind == Kind::Main
                {
                    self.out.pages.flow();
                }
                Ok(())
            }
            // It ends the text of some headers.
            Code::Stray(0) => Ok(()),
            Code::Stray(_) => {
                self.out.lose(What::Damage, How::Dropped);
                Ok(())
            }
            Code::Fixed(code, data) => self.fixed(code, data, story),
            Code::Group(group, which, data) => self.group(group, which, data, story, depth),
        }
    }

    // The codes.

    fn single(&mut self, byte: u8, story: &mut Story) -> Result<(), Error> {
        match byte {
            0x02 => {
                story.open.has_text = true;
                return self.out.put(story, pages::number().kind);
            }
            0x0a | 0x8c => {
                self.out.close(story)?;
                story.is_new_line = true;
            }
            0x0b | 0x0d => return self.out.soft_return(story),
            0x0c => return self.out.hard_page(story),
            0x81 | 0x82 => {
                story.state.alignment = if byte == 0x81 { Alignment::Justify } else { Alignment::Left };
            }
            0x86 => self.out.lose(What::Section, How::Dropped),
            0x87 => return self.out.columns_on(story),
            0x88 | 0xaf | 0xb0 => return self.out.columns_off(story),
            0x8a | 0x8b => story.state.no_lone_lines = byte == 0x8a,
            0x8d if story.kind == Kind::Note => {
                story.open.has_text = true;
                return self.out.put(story, InlineKind::NoteNumber);
            }
            // The number of a box, in its caption.
            0x8e => self.out.lose(What::Field, How::Dropped),
            0xa0 => return self.out.letters(story, "\u{a0}"),
            // A line or a page that ends where the text has a space of its own, or none.
            0x90 | 0x91 => story.open.end_line(),
            0x93 => return self.out.letters(story, "\u{200b}"),
            0x94 | 0x95 => {
                self.out.letters(story, "\u{200b}")?;
                story.open.end_line();
            }
            0xa9 => return self.out.letters(story, "-"),
            0xac => return self.out.letters(story, "\u{ad}"),
            0xaa | 0xab | 0xad | 0xae => {
                // At the end of a line or a page, that are ends of a line by themselves.
                self.out.letters(story, if byte < 0xac { "-" } else { "\u{ad}" })?;
                story.open.end_line();
            }
            // Codes for merging, and for working out numbers.
            0x01..0x20 | 0xa1..=0xa8 | 0xb1 => self.out.lose(What::Field, How::Dropped),
            // Marks for the program itself, and hyphenation.
            _ => {}
        }
        Ok(())
    }

    fn fixed(&mut self, code: u8, data: &[u8], story: &mut Story) -> Result<(), Error> {
        match code {
            0xc0 => match letter(data) {
                Some(letter) => self.out.letters(story, letter),
                None => {
                    self.out.lose(What::Character, How::Replaced);
                    self.out.letters(story, "\u{fffd}")
                }
            },
            0xc1 => self.jump(data, story),
            0xc2 => self.indent(data, story),
            0xc3 | 0xc4 => {
                let bit = 1u16.checked_shl(data[0].into()).unwrap_or(0);
                if bit == REDLINE && code == 0xc3 {
                    self.out.lose(What::Revision, How::Dropped);
                }
                styles::change_attribute(&mut story.state, code == 0xc3, data[0]);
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
                [b' '..=b'~', 0] => {
                    self.out.letters(story, std::str::from_utf8(&data[1..2]).unwrap_or_default())
                }
                _ => self.fixed(0xc0, &data[1..3], story),
            },
            // The end of an indent, that comes with the end of the paragraph.
            _ => Ok(()),
        }
    }

    /// A tab, or a code for text that is in the middle, right or back to the left.
    fn jump(&mut self, data: &[u8], story: &mut Story) -> Result<(), Error> {
        let (flags, target) = (data[0], number(data, 3));
        let margins = self.out.room(story, &story.state).margins;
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
                    self.out.lose(What::ParagraphFormat, How::Dropped);
                } else {
                    // Zero says nothing, so the edge of the paper is one.
                    let to = match target {
                        0 => ruler.before(margins[0], place),
                        1 => 0,
                        target => target,
                    };
                    self.out.begin(story)?;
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
        let leader = if flags & 0x10 != 0 { TabLeader::Dots } else { TabLeader::None };
        self.out.jump(Jump { at: 0, kind, target, leader, is_between }, story)
    }

    /// The rest of the paragraph starts at a tab stop.
    fn indent(&mut self, data: &[u8], story: &mut Story) -> Result<(), Error> {
        let (more, target) = (number(data, 1), number(data, 5));
        let margins = self.out.room(story, &story.state).margins;
        let place = story.open.place(margins[0]);
        let target = if target > 0 { target } else { story.state.ruler.after(margins[0], place) };
        self.out.begin(story)?;
        if data[0] & 1 != 0 {
            let from = if story.open.has_text { story.open.left.unwrap_or(margins[0]) } else { place };
            let more = if more > 0 { more } else { target - from };
            story.open.right = story.open.right.saturating_add(more.max(0));
        }
        let leader = if data[0] & 0x10 != 0 { TabLeader::Dots } else { TabLeader::None };
        self.out.indent(target, leader, story)
    }

    fn group(
        &mut self,
        group: u8,
        which: u8,
        data: &[u8],
        story: &mut Story,
        depth: usize,
    ) -> Result<(), Error> {
        if state::change(&mut story.state, group, which, data) {
            story.dress = None;
            return Ok(());
        }
        let is_page = story.kind == Kind::Main;
        let next = &mut self.out.pages.next;
        match (group, which) {
            (0xd0, 5) if is_page && data.len() >= 8 => {
                (next.top, next.bottom) = (number(data, 4), number(data, 6));
            }
            (0xd0, 7) if is_page => {
                let kept_away = data.get(1).copied().unwrap_or(0);
                // In the middle of a page it does nothing.
                if self.out.pages.is_fresh() && kept_away & 0x80 == 0 {
                    self.out.pages.kept_away |= kept_away;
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
                    self.out.know_font(font.name.as_ref(), self.fonts.family(font.name.as_ref()))?;
                    story.state.font = Rc::new(font);
                    story.dress = None;
                }
            }
            (0xd2, 1) => story.columns = columns(data).map(Rc::new),
            (0xd2, 11) => self.definition = table::definition(data).map(Rc::new),
            (0xd3, 4) if is_page => {
                let number = word(data, 2).unwrap_or(1);
                if number & 0x8000 != 0 || data.get(5) == Some(&1) {
                    self.out.lose(What::Section, How::Approximated);
                }
                self.out.pages.number = Some(u32::from(number & 0x7fff));
            }
            (0xd3, 7) if is_page => self.out.pages.is_odd = data.get(2).map(|&flag| flag != 0),
            (0xd3, 18) if is_page => {
                let style = before_zero(data.get(30..60).unwrap_or_default());
                let mut story = Story::new(Kind::Other, self.out.first.clone(), None);
                self.text(style, &mut story, depth + 1)?;
                // A style in it would only make another section of the same.
                story.open.inlines.iter_mut().for_each(|inline| inline.style = None);
                self.out.pages.next.number_style = Rc::new(story.open.inlines);
            }
            // The numbers of notes, and lines with numbers.
            (0xd3, 2 | 3) | (0xd2, 3 | 4) => self.out.lose(What::Note, How::Approximated),
            (0xd3, 5) => self.out.lose(What::Section, How::Dropped),
            (0xd3, 6) if data.first().is_some_and(|flags| flags & 3 == 0) => {
                let by = word(data, 3).unwrap_or(0);
                self.out.move_down(i32::from(by.cast_signed()), story);
            }
            // Text at a place of its own.
            (0xd3, 6) => self.out.lose(What::ParagraphFormat, How::Dropped),
            // What a number is put on in its column: a point or a comma, or something else.
            (0xd3, 0) if !matches!(data.get(2), Some(b'.' | b',')) => {
                self.out.lose(What::ParagraphFormat, How::Approximated);
            }
            // How wide letters and spaces are, in percents, and pairs of letters that come closer.
            (0xd3, 10) if [4, 6].iter().any(|&at| !matches!(number(data, at), 0 | 100)) => {
                self.out.lose(What::CharacterFormat, How::Dropped);
            }
            (0xd9, 3) if data.get(1) == Some(&1) => self.out.lose(What::CharacterFormat, How::Dropped),
            (0xd9, 6) => self.out.lose(What::CharacterFormat, How::Dropped),
            // From right to left.
            (0xd3, 19) if data.get(1).is_some_and(|to| to & 2 != 0) => {
                self.out.lose(What::ParagraphFormat, How::Dropped);
            }
            // What only a printer knows, and what only another version does.
            (0xd9, 0 | 7) => self.out.lose(What::Own, How::Dropped),
            // Text that is not shown, as it does not fit in its cell.
            (0xd4, 4) => self.out.lose(What::Character, How::Dropped),
            (0xd5, 0..=3) => return self.band(which, data, story, depth),
            (0xd6, 0 | 1) => return self.note(which, data, story, depth),
            // Marks for a table of contents, a list or a reference.
            (0xd7, 0 | 8) => self.out.lose(What::Bookmark, How::Dropped),
            (0xd7, 7) => {
                self.out.lose(What::Field, How::Replaced);
                let name = before_zero(data.get(1..).unwrap_or_default());
                if let Some(shown) = data.get(name.len() + 2..) {
                    return self.text(shown, story, depth + 1);
                }
            }
            (0xd7, 1) => {}
            (0xd7, _) => self.out.lose(What::Field, How::Dropped),
            (0xd8, 0) => {
                let is_time = !data.iter().any(|byte| (b'1'..=b'6').contains(byte));
                let kind = if is_time { FieldKind::Time } else { FieldKind::Date };
                story.open.has_text = true;
                return self.out.put(story, InlineKind::Field(Field { kind, result: Vec::new() }));
            }
            (0xd8, 1) => return self.number(data, story, depth),
            (0xd2, 2) => {
                self.outline = data.get(40..64).map(|levels| styles::Levels::new(levels, data.get(100)))
            }
            (0xd8, 2) => {
                // Characters on top of each other.
                let text = data.get(2..).unwrap_or_default();
                if let Some(letter) = on_top(text) {
                    return self.out.letters(story, &letter);
                }
                self.out.lose(What::Character, How::Approximated);
                return self.text(text, story, depth + 1);
            }
            (0xd8, 3) => return self.text(data, story, depth + 1),
            // So many lines from here on stay on one page.
            (0xd9, 1) => story.is_held = true,
            (0xd9, 2) => self.out.lose(What::Comment, How::Dropped),
            (0xda, 0..=4) => return self.a_box(data, story, depth),
            (0xda, 5) => match rule(data) {
                Some(rule) => self.out.rule(rule, story),
                None => self.out.lose(What::Object, How::Dropped),
            },
            (0xda, _) => self.out.lose(What::Object, How::Dropped),
            (0xdb, 0 | 1) => self.style(which == 0, data, story)?,
            // The codes of an open style hold on like others, and no text is said to be in it.
            (0xdb, 2) => self.out.lose(What::Style, How::Replaced),
            (0xdc, 0) => self.cell(data, story)?,
            (0xdc, 1) | (0xdd, 1 | 3) => {
                self.row(data, story)?;
                if group == 0xdd && is_page {
                    self.out.pages.flow();
                }
                // After a hard page.
                story.open.starts_page = which == 3 && !story.frames.is_empty();
            }
            (0xdc, 2) | (0xdd, 2) => {
                if let Some(at) = story.frames.iter().rposition(|frame| matches!(frame, Frame::Table { .. }))
                {
                    while story.frames.len() > at {
                        self.out.end_frame(story)?;
                    }
                }
                if group == 0xdd && is_page {
                    self.out.pages.flow();
                }
            }
            // A formula as it was typed, with its length before it.
            (0xdf, 0) => {
                let (len, text) = (number(data, 6) as usize, data.get(8..).unwrap_or_default());
                return self.text(&text[..len.min(text.len())], story, depth + 1);
            }
            (0xde, _) => self.out.lose(What::Field, How::Dropped),
            (0xd0..=0xd9 | 0xdb, _) => {}
            _ => self.out.lose(What::Unknown, How::Dropped),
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
        self.out.pages.next.bands[usize::from(which)] = band;
        Ok(())
    }

    fn note(&mut self, which: u8, data: &[u8], story: &mut Story, depth: usize) -> Result<(), Error> {
        let (kind, from) = match which {
            0 => (NoteKind::Footnote, 15 + 2 * usize::from(data.get(3).copied().unwrap_or(0))),
            _ => (NoteKind::Endnote, 7),
        };
        if story.kind == Kind::Note {
            self.out.lose(What::Note, How::Dropped);
            return Ok(());
        }
        let blocks = self.story(data.get(from..).unwrap_or_default(), Kind::Note, None, depth)?;
        self.out.note(kind, blocks, story)
    }

    /// A box with a picture, a text or a formula.
    fn a_box(&mut self, data: &[u8], story: &mut Story, depth: usize) -> Result<(), Error> {
        const CAPTION: usize = 117;
        let Some((head, rest)) = data.split_at_checked(CAPTION) else {
            self.out.lose(What::Damage, How::Dropped);
            return Ok(());
        };
        let (caption, text) = rest.split_at(usize::from(word(head, 115).unwrap_or(0)).min(rest.len()));
        let size = |shown: usize, wanted: usize| match number(head, shown) {
            0 => number(head, wanted),
            shown => shown,
        };
        let (width, height) = (size(4, 103), size(6, 105));
        let left = self.out.first.margins[0];
        let inside = number(head, 20) + number(head, 22);
        let edges = [left, left + (width - inside).max(HALF_INCH)];
        match head[48] {
            // Pictures that are in the file, whatever they were before WordPerfect took them in.
            128.. | 2 => match self.picture(number(head, 109))? {
                Some(picture) => {
                    let two = |at: usize| [number(head, at), number(head, at + 2)];
                    let lies = Lies {
                        own: two(34),
                        scale: two(40).map(|percent| if percent == 0 { ONE } else { percent * ONE / 100 }),
                        shift: two(44).map(|n| i32::from(n as i16)),
                        is_other: number(head, 38) != 0,
                        ..Lies::default()
                    };
                    if head[2] & 3 != 2 || lies.is_other {
                        self.out.lose(What::Picture, How::Approximated);
                    }
                    let ([left, right], [top, bottom]) = (two(20), two(24));
                    let placed = lies.place(picture, [width, height], Sides { top, right, bottom, left });
                    story.open.has_text = true;
                    self.out.put(story, InlineKind::Picture(placed))?;
                }
                None => self.out.lose(What::Picture, How::Dropped),
            },
            8 => {
                self.out.lose(What::Object, How::Replaced);
                self.text(text, story, depth + 1)?;
            }
            16 if !text.is_empty() => {
                self.out.begin(story)?;
                // Like a letter, in a line.
                story.open.is_box = head[2] & 3 == 2;
                if !story.open.is_box {
                    self.out.lose(What::Object, How::Replaced);
                }
                let blocks = self.story(text, Kind::Other, Some(edges), depth)?;
                story.after.extend(blocks);
            }
            _ => self.out.lose(What::Object, How::Dropped),
        }
        if !caption.is_empty() {
            self.out.begin(story)?;
            let blocks = self.story(caption, Kind::Other, Some(edges), depth)?;
            story.after.extend(blocks);
        }
        Ok(())
    }

    /// The picture with this number in the file.
    fn picture(&mut self, number: i32) -> Result<Option<PictureId>, Error> {
        let number = number as u16;
        let Some(data) = self.parts.pictures.get(usize::from(number)) else { return Ok(None) };
        // The file has it without the head that a file of its own has.
        self.out.picture(number, PictureKind::Wpg, &[&crate::WPG_HEAD, data]).map(Some)
    }

    fn row(&mut self, data: &[u8], story: &mut Story) -> Result<(), Error> {
        if matches!(story.frames.last(), Some(Frame::Table { .. })) {
            self.out.close_cell(story)?;
        } else {
            let Some(definition) = self.definition.clone() else {
                self.out.lose(What::Table, How::Dropped);
                return Ok(());
            };
            self.out.start_frame(story)?;
            let edge = self.out.room(story, &story.state).edges[0];
            let before = std::mem::take(&mut story.blocks);
            let table = Box::new(TableFrame::new(definition, edge));
            story.frames.push(Frame::Table { table, before, alignment: story.state.alignment });
        }
        self.out.budget.memory(size_of::<Row>())?;
        if let Some(Frame::Table { table, .. }) = story.frames.last_mut() {
            table.end_row();
            table::start_row(table, data);
        }
        Ok(())
    }

    fn cell(&mut self, data: &[u8], story: &mut Story) -> Result<(), Error> {
        if !matches!(story.frames.last(), Some(Frame::Table { .. })) {
            // Without a table it is only text that starts somewhere else.
            self.out.lose(What::Table, How::Dropped);
            return self.out.close_any(story);
        }
        self.out.close_cell(story)?;
        if let Some(Frame::Table { table, alignment, .. }) = story.frames.last_mut() {
            let (attributes, place) = table::start_cell(table, data);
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
                self.out.lose(What::ParagraphFormat, How::Approximated);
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
