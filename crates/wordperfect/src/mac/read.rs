//! From a file of WordPerfect for the Macintosh to a document.

mod boxes;
mod numbers;
mod state;
mod table;

use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;

use docmeleon_core::{Color, Error, How, Length, Limits, Losses, Place as Where, Rgb, What};
use docmeleon_packing::wordperfect::{Version, text_of};
use docmeleon_packing::{charset, mac_font};
use docmeleon_text::*;

use super::codes::{Code, Kept, codes, kept};
use super::file::{File, Parts};
use crate::build::pages::{self, Band, MarginCounts};
use crate::build::state::{BaseFont, HALF_INCH, Signs, State, length};
use crate::build::story::{Along, Columns as Defined, Edges, Jump, Kind, Rule, Story};
use crate::build::styles::NewStyle;
use crate::build::table::{CellLines, Frame, TableFrame};
use crate::build::{Builder, not_with_next};
use boxes::{NewBox, around, picture_kind};
use numbers::Counts;

/// The room that a header has below it, which is in what a file says of its height.
const APART: i32 = 200;
/// Stands where a code says nothing of a length.
const NOT_SAID: i32 = i32::MIN;
/// How thick a drawn line is, of which a file does not say it.
const RULE: Length = Length::points(1);
/// No table has more columns.
const MOST_COLUMNS: usize = 255;

/// Reads the document in a file, and says what of it the document does not have.
pub fn read(file: &File<'_>, limits: &Limits) -> Result<(Document, Losses), Error> {
    let parts = file.parts(limits)?;
    let mut reader = Reader {
        parts: &parts,
        counts: Counts::default(),
        at: None,
        bookmarks: Vec::new(),
        out: Builder::new(state::first(), limits),
    };
    if parts.is_damaged {
        reader.out.losses.add(What::Damage, How::Dropped, Where::Document);
    }
    reader.document()?;
    Ok((reader.out.document, reader.out.losses))
}

struct Reader<'p> {
    parts: &'p Parts<'p>,
    counts: Counts,
    /// About where the text is in its line, if it is not where the line starts.
    at: Option<i32>,
    /// The names of the bookmarks that have not ended yet.
    bookmarks: Vec<Arc<str>>,
    out: Builder,
}

fn word(data: &[u8], at: usize) -> Option<u16> {
    data.get(at..)?.first_chunk().map(|bytes| u16::from_be_bytes(*bytes))
}

fn long(data: &[u8], at: usize) -> Option<i32> {
    data.get(at..)?.first_chunk().map(|bytes| i32::from_be_bytes(*bytes))
}

/// So many 65536ths of a point in the unit of the builder, 1200 to an inch.
fn units(n: i32) -> i32 {
    ((i64::from(n) * 50 + 0x1_8000).div_euclid(0x3_0000)) as i32
}

/// A text with its length before it.
fn pascal(data: &[u8], at: usize) -> Option<&[u8]> {
    let (&len, text) = data.get(at..)?.split_first()?;
    text.get(..len.into())
}

/// The letters in some bytes of the Macintosh.
fn letters_of(text: &[u8]) -> String {
    charset::mac_roman_text(text).chars().filter(|c| !c.is_control()).collect()
}

fn text_at(data: &[u8], at: usize) -> String {
    letters_of(pascal(data, at).unwrap_or_default())
}

/// The character that a code stands for: the one of the Macintosh in the font of the text, a set of WordPerfect's and a number in that. Not
/// all of them are always there.
fn character(data: &[u8], signs: Signs) -> Option<String> {
    let &[mac, set, number] = data.first_chunk()?;
    let own = text_of(set, number, Version::Five1);
    match own {
        // These are nearly the same signs, and the ones of the Macintosh are meant: a bullet and quotes, and the bullet of Symbol.
        Some(_) if set == 4 && matches!(mac, 0xa5 | 0xd2 | 0xd4) => {}
        Some("∙") if matches!(mac, 0xa5 | 0xb7) => return Some("•".to_owned()),
        Some(own) => return Some(own.to_owned()),
        None if mac == 0 => return None,
        None => {}
    }
    Some(match (signs, mac) {
        (Signs::All, _) => char::from_u32(0xf000 + u32::from(mac))?.to_string(),
        (Signs::Keys, 0x11..=0x14) => mac_font::CHICAGO_SIGNS[usize::from(mac - 0x11)].to_string(),
        (_, 0..0x20 | 0x7f) => return None,
        _ => charset::old_mac_roman(mac).to_string(),
    })
}

/// About how wide text is, in thousandths of the size of its font.
fn width(text: &str, is_fixed: bool) -> i64 {
    let of = |c: char| match c {
        _ if is_fixed => 600,
        ' ' | 'i' | 'j' | 'l' | 't' | 'f' | 'I' | '.' | ',' | ':' | ';' | '!' | '\'' | '|' | '(' | ')'
        | '-' => 290,
        'm' | 'w' | 'M' | 'W' | '\u{2014}' => 800,
        'A'..='Z' => 680,
        '\u{300}'..='\u{36f}' | '\u{ad}' => 0,
        _ => 510,
    };
    text.chars().map(of).sum()
}

impl Reader<'_> {
    fn document(&mut self) -> Result<(), Error> {
        let parts = self.parts;
        self.paper();
        let mut state = self.out.first.clone();
        // The style that a document starts with stands before its text.
        let mut is_first = false;
        self.out.budget.work(parts.text.len())?;
        for code in kept(parts.text) {
            match code {
                Code::Group(0xdb, 3, _) => is_first = true,
                Code::Group(0xdb, 0, _) if is_first => break,
                Code::Group(group, which, data) if is_first => {
                    state::change(&mut state, group, which, data);
                }
                Code::Fixed(0xc3, &[number, flags]) if is_first => {
                    state::change_attribute(&mut state, flags & 0x80 == 0, number);
                }
                Code::Letters(_) if !is_first => break,
                _ => {}
            }
        }
        self.out.first = state;
        self.most()?;

        let mut story = Story::new(Kind::Main, self.out.first.clone(), None);
        self.text(parts.text, &mut story, 0)?;
        self.out.finish(&mut story)?;
        self.out.end(story.blocks)
    }

    /// Takes over the paper from what the Macintosh knows of printing.
    fn paper(&mut self) {
        let record = self.parts.resource(b"PtPt", 1).unwrap_or_default();
        let edge = |i: usize| word(record, 2 * i).map_or(0, |n| i32::from(n.cast_signed()));
        let paper =
            [edge(11) - edge(9), edge(10) - edge(8)].map(|points| units(points.saturating_mul(1 << 16)));
        if paper.iter().all(|side| (HALF_INCH..=1200 * 100).contains(side)) {
            self.out.pages.next.paper = paper;
        }
    }

    /// Finds the font and the margins that most of the text has: those are what the document says of itself.
    fn most(&mut self) -> Result<(), Error> {
        let mut margins = MarginCounts::default();
        let mut fonts: HashMap<(Option<Arc<str>>, u16), usize> = HashMap::new();
        let mut now = self.out.first.clone();
        self.out.budget.work(self.parts.text.len())?;
        for code in kept(self.parts.text) {
            match code {
                Code::Letters(letters) => {
                    margins.add(now.margins, letters.len());
                    let font = (now.font.name.clone(), now.font.size);
                    if fonts.len() < 256 || fonts.contains_key(&font) {
                        *fonts.entry(font).or_default() += letters.len();
                    }
                }
                Code::Group(group @ 0xd0, which @ 1, data)
                | Code::Group(group @ 0xd1, which @ (1 | 2), data) => {
                    state::change(&mut now, group, which, data);
                }
                _ => {}
            }
        }
        let first = &self.out.first;
        self.out.edges = margins.most().unwrap_or(first.margins);
        let mut chars = first.chars();
        let most = fonts.into_iter().max_by(|(a, m), (b, n)| (m, b).cmp(&(n, a)));
        if let Some(((name, size), _)) = most {
            let font = Rc::new(BaseFont::new(name, size, 0));
            chars = State { font, ..first.clone() }.chars();
        }
        self.out.document.default_paras = first.paras();
        self.out.document.default_chars = chars;
        Ok(())
    }

    /// Reads codes into a text.
    fn text(&mut self, text: &[u8], story: &mut Story, depth: usize) -> Result<(), Error> {
        self.out.budget.depth(depth)?;
        self.out.budget.work(text.len())?;
        let mut all = kept(text);
        self.out.budget.memory(all.memory())?;
        while let Some(code) = all.next() {
            match code {
                Code::Letters(letters) => {
                    // They are ASCII.
                    let letters = std::str::from_utf8(letters).unwrap_or_default();
                    if story.state.more.signs == Signs::All {
                        let sign = |c: char| {
                            if c == ' ' { c } else { char::from_u32(0xf000 + c as u32).unwrap_or(c) }
                        };
                        self.letters(&letters.chars().map(sign).collect::<String>(), story)?;
                    } else {
                        self.letters(letters, story)?;
                    }
                }
                Code::Single(byte) => self.single(byte, story)?,
                Code::Fixed(code, data) => self.fixed(code, data, story)?,
                Code::Group(0xdb, which, data) => self.style(which, data, all.clone(), story)?,
                Code::Group(group, which, data) => self.group(group, which, data, story, depth)?,
                Code::Stray(0) => {}
                Code::Stray(_) => self.out.lose(What::Damage, How::Dropped),
            }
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
        // Where the text is, its numbers and its bookmarks are its own.
        let (at, counts) = (self.at.take(), std::mem::take(&mut self.counts));
        let bookmarks = std::mem::take(&mut self.bookmarks);
        self.text(text, &mut story, depth + 1)?;
        (self.at, self.counts, self.bookmarks) = (at, counts, bookmarks);
        self.out.finish(&mut story)?;
        Ok(story.blocks)
    }

    // Where the text is in its line. How wide letters are is not known here, so that this is only about right.

    /// The place where the line starts.
    fn start(&self, story: &Story) -> i32 {
        let more = &story.state.more;
        let margin = self.out.room(story, &story.state).margins[0];
        if story.open.lines > 0 {
            return story.open.left.unwrap_or(margin);
        }
        story.open.place(margin.saturating_add(more.first_line))
    }

    fn letters(&mut self, letters: &str, story: &mut Story) -> Result<(), Error> {
        let place = self.at.unwrap_or_else(|| self.start(story));
        let font = &story.state.font;
        let is_fixed = font
            .name
            .as_deref()
            .and_then(mac_font::number)
            .is_some_and(|font| mac_font::is_monospaced(font.0));
        // The size is in 3600ths of an inch.
        let wide = width(letters, is_fixed).saturating_mul(font.size.into()) / 3000;
        self.at = Some(place.saturating_add(i32::try_from(wide).unwrap_or(i32::MAX)));
        self.out.letters(story, letters)
    }

    fn end_line(&mut self, story: &mut Story) {
        story.open.end_line();
        self.at = None;
    }

    fn soft_return(&mut self, story: &mut Story) -> Result<(), Error> {
        self.at = None;
        self.out.soft_return(story)
    }

    fn hard_return(&mut self, story: &mut Story) -> Result<(), Error> {
        self.at = None;
        self.out.close(story)?;
        story.is_new_line = true;
        Ok(())
    }

    // The codes.

    fn single(&mut self, byte: u8, story: &mut Story) -> Result<(), Error> {
        match byte {
            0x80 => self.hard_return(story),
            0x81 => {
                self.at = None;
                self.out.new_page(story)
            }
            0x82 | 0x84 | 0x85 => self.tab(0, 0, story),
            0x90 => match self.bookmarks.pop() {
                Some(name) => self.out.put(story, InlineKind::Bookmark(Bookmark::End(name))),
                None => Ok(()),
            },
            0x91 => self.out.end_link(story),
            0x96 => self.letters("-", story),
            0x97 => self.letters("\u{ad}", story),
            0xa0 => self.letters("\u{a0}", story),
            // Marks for the program itself.
            _ => Ok(()),
        }
    }

    fn fixed(&mut self, code: u8, data: &[u8], story: &mut Story) -> Result<(), Error> {
        match (code, data) {
            (0xc0, _) => {
                if let Some(letter) = character(data, story.state.more.signs) {
                    return self.letters(&letter, story);
                }
                self.out.lose(What::Character, How::Replaced);
                self.letters("\u{fffd}", story)
            }
            (0xc1, &[kind, flags, ..]) => {
                let by = long(data, 2).map_or(0, units);
                match kind {
                    0 => self.tab(flags, by, story),
                    1 | 2 => {
                        let margins = self.out.room(story, &story.state).margins;
                        let middle = margins[0] + (margins[1] - margins[0]) / 2;
                        let (kind, target) =
                            if kind == 1 { (TabKind::Center, middle) } else { (TabKind::Right, margins[1]) };
                        let leader = state::look(flags).1;
                        self.jump(Jump { at: 0, kind, target, leader, is_between: true }, story)
                    }
                    3 => self.back(by, story),
                    _ => {
                        // Letters that are closer to each other, or further apart.
                        self.out.lose(What::CharacterFormat, How::Dropped);
                        Ok(())
                    }
                }
            }
            (0xc2, &[kind, ..]) => self.indent(kind & 1 != 0, long(data, 1).map_or(0, units), story),
            (0xc3, &[number, flags]) => {
                state::change_attribute(&mut story.state, flags & 0x80 == 0, number);
                story.dress = None;
                Ok(())
            }
            (0xc5, &[is_end, ..]) => {
                story.state.is_block = is_end == 0;
                if is_end != 0 && story.open.state.is_none() {
                    // What comes next is not with the last one.
                    not_with_next(story.blocks.last_mut().map(std::slice::from_mut).unwrap_or_default());
                }
                Ok(())
            }
            // The end of the indents, that comes with the end of the paragraph, and marks of the program's own.
            _ => Ok(()),
        }
    }

    fn jump(&mut self, jump: Jump, story: &mut Story) -> Result<(), Error> {
        self.out.jump(jump, story)?;
        self.at = Some(jump.target);
        Ok(())
    }

    /// A tab. The file says how much room there was between what comes before it and after it, if WordPerfect ever laid it out, and
    /// not to which stop it goes.
    fn tab(&mut self, flags: u8, by: i32, story: &mut Story) -> Result<(), Error> {
        let (kind, leader) = state::look(flags);
        let left = self.out.room(story, &story.state).margins[0];
        // Where the text is at least, and about.
        let least = self.start(story);
        let place = self.at.unwrap_or(least).max(least);
        let ruler = &story.state.ruler;
        let target = if by <= 0 {
            ruler.next_of(left, place, kind).unwrap_or_else(|| ruler.after(left, place))
        } else if kind == TabKind::Left {
            let to = place.saturating_add(by);
            if place == least { to } else { ruler.nearest(left, to, kind, least + by - 2).unwrap_or(to) }
        } else {
            // Its text comes before the stop, or around it.
            let to = place.saturating_add(by);
            let from = to - (place - least) / 8 - 2;
            ruler.next_of(left, from, kind).unwrap_or(to)
        };
        self.jump(Jump { at: 0, kind, target, leader, is_between: false }, story)
    }

    /// Back to the left by so much.
    fn back(&mut self, by: i32, story: &mut Story) -> Result<(), Error> {
        if story.open.has_text {
            self.out.lose(What::ParagraphFormat, How::Dropped);
            return Ok(());
        }
        let place = self.start(story);
        let to = if by < 0 {
            place.saturating_add(by)
        } else {
            story.state.ruler.before(self.out.room(story, &story.state).margins[0], place)
        };
        self.out.begin(story)?;
        story.open.clear_start();
        (story.open.start, self.at) = (Some(to), None);
        Ok(())
    }

    /// The rest of the paragraph starts so much further in than it did, and if this is for both sides it ends as much earlier.
    fn indent(&mut self, is_double: bool, by: i32, story: &mut Story) -> Result<(), Error> {
        let margin = self.out.room(story, &story.state).margins[0];
        let from = story.open.left.unwrap_or(margin);
        let target = if by > 0 {
            from.saturating_add(by)
        } else {
            story.state.ruler.after(margin, self.at.unwrap_or_else(|| self.start(story)))
        };
        self.out.begin(story)?;
        if is_double {
            story.open.right = story.open.right.saturating_add((target - from).max(0));
        }
        self.out.indent(target, TabLeader::None, story)?;
        self.at = story.open.has_text.then_some(target);
        Ok(())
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
        match (group, which) {
            (0xd0, _) if is_page => self.page(which, data),
            (0xd2, 1) => self.columns(data, story)?,
            (0xd2, 2) => {
                if let Some(counts) = Counts::new(data) {
                    self.counts = counts;
                }
            }
            (0xd2, 3) => self.options(data.get(16..).unwrap_or_default()),
            // What a number is put on in its column: a point or a comma, or something else.
            (0xd3, 0) if !matches!(word(data, 8), Some(0x2e | 0x2c | 0)) => {
                self.out.lose(What::ParagraphFormat, How::Approximated);
            }
            (0xd3, 4) if is_page => {
                self.out.pages.next.numbers = match data.get(3) {
                    Some(1) => NumberKind::LowerRoman,
                    _ => NumberKind::Decimal,
                };
                self.out.pages.number = word(data, 4).map(u32::from);
            }
            // Numbers of lines.
            (0xd3, 5) if word(data, 8).is_some_and(|flags| flags & 0xf000 != 0) => {
                self.out.lose(What::Section, How::Dropped);
            }
            (0xd3, 12 | 3) => {
                let kind = if which == 12 { NoteKind::Footnote } else { NoteKind::Endnote };
                if self.out.document.notes.iter().any(|note| note.kind == kind) {
                    self.out.lose(What::Note, How::Approximated);
                } else {
                    let document = &mut self.out.document;
                    let numbers = if which == 12 { &mut document.footnotes } else { &mut document.endnotes };
                    numbers.start = word(data, 2).map_or(1, u32::from);
                }
            }
            (0xd5, 0..=3) if is_page => return self.band(which, data, depth),
            (0xd6, 0 | 1) => return self.note(which, data, story, depth),
            (0xd7..=0xd9, _) => return self.item(group, which, data, story),
            (0xda, 6) => {
                let wide = long(data, 0).map_or(0, units);
                let look = Border { kind: BorderKind::Single, width: RULE, color: Color::Auto };
                let margins = self.out.room(story, &story.state).margins;
                let is_all = (margins[1] - margins[0]).abs_diff(wide) <= 20;
                let along = if is_all { Along::All } else { Along::Part(story.state.alignment, wide) };
                self.out.rule(Rule { look, along }, story);
            }
            (0xda, _) => return self.a_box(which, data, story, depth),
            (0xdc, _) => return self.line_end(which, story),
            (0xde, 1) => {
                let name = text_at(data, 2);
                let kind = FieldKind::Word(format!("MERGEFIELD \"{}\"", name.replace(['"', '\\'], "")));
                let shown = Inline::text(format!("«{name}»"));
                self.out.budget.memory(3 * name.len())?;
                self.out.show(story, InlineKind::Field(Field { kind, result: vec![shown] }))?;
            }
            (0xde, _) => self.out.lose(What::Field, How::Dropped),
            (0xdf, 0 | 1) => self.around(which, data, story),
            (0xdf, 2 | 3) => {
                if around(data).is_some_and(|around| around != boxes::Around::default()) {
                    self.out.lose(What::Section, How::Dropped);
                }
            }
            (0xe2, 1) => return self.table(data, story),
            (0xe2, _) => self.cell_says(which, data, story),
            // A cell with something to work out, of which the text has the outcome, and how such is written.
            (0xe3, 0) => self.out.lose(What::Field, How::Replaced),
            (0xe3, _) => {}
            // What boxes and notes are to be like, and what only the program itself knows.
            (0xd0..=0xdf, _) => {}
            _ => self.out.lose(What::Unknown, How::Dropped),
        }
        Ok(())
    }

    /// What codes say of pages.
    fn page(&mut self, which: u8, data: &[u8]) {
        let pages = &mut self.out.pages;
        match which {
            5 => {
                if let Some(top) = long(data, 8).filter(|&top| top != NOT_SAID) {
                    pages.next.top = units(top).max(0);
                }
                if let Some(bottom) = long(data, 12).filter(|&bottom| bottom != NOT_SAID) {
                    pages.next.bottom = units(bottom).max(0);
                }
            }
            // In the middle of a page it does nothing.
            7 if pages.is_fresh() => pages.kept_away |= (word(data, 2).unwrap_or(0) & 0x3f) as u8,
            8 => pages.next.number = data.get(1).copied().filter(|&place| place <= 8).unwrap_or(0),
            _ => {}
        }
    }

    /// Ends of lines, and what comes with them. Those that WordPerfect put there itself at the end of a page have an odd number.
    fn line_end(&mut self, which: u8, story: &mut Story) -> Result<(), Error> {
        match which {
            0 | 1 => self.soft_return(story)?,
            // 6 is one that has no line because it is at the top of a page, and 10 is one that other programs write.
            2 | 3 | 6 | 10 => self.hard_return(story)?,
            4 | 5 | 16 | 17 => self.end_line(story),
            7 => {
                self.at = None;
                self.out.new_page(story)?;
            }
            8 | 9 => {
                self.at = None;
                let is_beside = matches!(story.frames.last(), Some(Frame::Parallel { .. }));
                if is_beside || story.kind == Kind::Main && self.out.pages.next.columns.is_some() {
                    self.out.hard_page(story)?;
                } else {
                    self.out.close_any(story)?;
                }
            }
            12..=15 => {
                self.letters(if which < 14 { "-" } else { "\u{ad}" }, story)?;
                self.end_line(story);
            }
            22..=25 => self.cell(which >= 24, story)?,
            26 | 27 => self.end_table(story)?,
            _ => {}
        }
        if matches!(which, 1 | 3 | 5 | 13 | 15 | 17 | 23 | 25 | 27) && story.kind == Kind::Main {
            self.out.pages.flow();
        }
        Ok(())
    }

    /// Something in the text that is not letters.
    fn item(&mut self, group: u8, which: u8, data: &[u8], story: &mut Story) -> Result<(), Error> {
        match (group, which) {
            // Marks for a table of contents, a list, an index or a reference.
            (0xd7, 0 | 3 | 8) => self.out.lose(What::Bookmark, How::Dropped),
            (0xd7, 7) => {
                let name = pascal(data, 1).map_or(0, <[u8]>::len);
                self.out.lose(What::Field, How::Replaced);
                self.letters(&text_at(data, name + 2), story)?;
            }
            (0xd8, 0) => {
                let shown = pascal(data, 11).unwrap_or_default();
                // After it comes how it is written: the day, the month and the year have the lowest numbers.
                let format = pascal(data, 12 + shown.len()).unwrap_or_default();
                let is_date = format.iter().any(|&part| matches!(part, 1..=9 | 0x13));
                let kind = if is_date || format.is_empty() { FieldKind::Date } else { FieldKind::Time };
                self.out.begin(story)?;
                story.open.has_text = true;
                story.open.close_date();
                story.open.date = Some(story.open.inlines.len());
                self.out.put(story, InlineKind::Field(Field { kind, result: Vec::new() }))?;
                self.letters(&letters_of(shown), story)?;
                story.open.close_date();
            }
            (0xd8, 1) => self.number(data, story)?,
            // The number of a box, in the text below it.
            (0xd8, 4) => {
                self.out.lose(What::Field, How::Replaced);
                self.letters(&text_at(data, 4), story)?;
            }
            (0xd8, 6) => {
                self.out.show(story, pages::number().kind)?;
            }
            (0xd8, 7 | 8) if story.kind == Kind::Note => {
                self.out.show(story, InlineKind::NoteNumber)?;
            }
            // So many lines from here on stay on one page.
            (0xd9, 1) => story.is_held = data.get(2).is_some_and(|&lines| lines > 0),
            (0xd9, 2) => {
                let name: Arc<str> = text_at(data, 6).into();
                self.out.budget.memory(name.len() + size_of::<Arc<str>>())?;
                self.bookmarks.push(name.clone());
                self.out.put(story, InlineKind::Bookmark(Bookmark::Start(name)))?;
            }
            (0xd9, 3) => self.link(data, story)?,
            _ => {}
        }
        Ok(())
    }

    /// A link to a bookmark, to another file or to a page of the web.
    fn link(&mut self, data: &[u8], story: &mut Story) -> Result<(), Error> {
        let name = text_at(data, 5);
        let address = data.get(6 + pascal(data, 5).map_or(0, <[u8]>::len)..).unwrap_or_default();
        let address = address.split(|&byte| byte == 0).next().unwrap_or_default();
        let mut target = letters_of(address);
        if !name.is_empty() {
            target.push('#');
            target.push_str(&name);
        }
        if target.is_empty() {
            self.out.lose(What::Field, How::Replaced);
            return Ok(());
        }
        self.out.start_link(target, story)
    }

    /// A style starts or ends. Its codes stand in the text too.
    fn style(&mut self, which: u8, data: &[u8], after: Kept<'_>, story: &mut Story) -> Result<(), Error> {
        match which {
            1 => {}
            2 => {
                story.styles.pop();
                return Ok(());
            }
            _ => return Ok(()),
        }
        let number = word(data, 4).unwrap_or(0);
        let kind = StyleKind::Character;
        let style = match self.out.known_style(kind, number) {
            Some(style) => style,
            None => {
                let mut state = self.out.first.clone();
                for code in after {
                    self.out.budget.work(1)?;
                    match code {
                        Code::Group(0xdb, 0, _) => break,
                        Code::Group(group, which, data) => {
                            state::change(&mut state, group, which, data);
                        }
                        Code::Fixed(0xc3, &[number, flags]) => {
                            state::change_attribute(&mut state, flags & 0x80 == 0, number);
                        }
                        _ => {}
                    }
                }
                let name = text_at(data, 6);
                // Those of the program itself, for notes and headers, are none to the user.
                let is_own = name.starts_with("{WP}");
                let name = if name.trim().is_empty() { "Style".to_owned() } else { name };
                let new = (!is_own).then_some(NewStyle { name, heading: None, state });
                self.out.add_style(kind, number, new)?
            }
        };
        self.out.budget.memory(size_of::<Option<StyleId>>())?;
        story.start_style(style);
        Ok(())
    }

    /// Columns start or end.
    fn columns(&mut self, data: &[u8], story: &mut Story) -> Result<(), Error> {
        // A kind, and with it a number of columns, their widths in parts of all and the room between them.
        let len = |data: &[u8]| match *data {
            [kind, count, ..] if kind > 0 => {
                2 + 2 * usize::from(count) + 4 * usize::from(count).saturating_sub(1)
            }
            _ => 1,
        };
        let new = data.get(len(data)..).unwrap_or_default();
        self.out.columns_off(story)?;
        self.at = None;
        let &[kind, count, ref rest @ ..] = new else { return Ok(()) };
        if kind == 0 || count < 2 {
            return Ok(());
        }
        let column = |i: usize| Some((word(rest, 6 * i)?, long(rest, 6 * i + 2).map_or(0, units).max(0)));
        let sizes: Vec<(u16, i32)> = (0..count.into()).map_while(column).collect();
        let apart = |i: usize| if i + 1 < sizes.len() { sizes[i].1 } else { 0 };
        let margins = self.out.pages.edges(story.state.margins);
        let room = (0..sizes.len())
            .fold(margins[1].saturating_sub(margins[0]), |room, i| room.saturating_sub(apart(i)));
        let mut at = margins[0];
        let mut edges: Vec<Edges> = Vec::with_capacity(sizes.len());
        for (i, &(part, _)) in sizes.iter().enumerate() {
            let wide = ((i64::from(room.max(0)) * i64::from(part) + 0x8000) >> 16) as i32;
            edges.push([at, at.saturating_add(wide.max(1))]);
            at = at.saturating_add(wide).saturating_add(apart(i));
        }
        if edges.len() < 2 {
            self.out.lose(What::Damage, How::Dropped);
            return Ok(());
        }
        story.columns = Some(Rc::new(Defined { edges, is_parallel: kind >= 3, is_kept: kind == 4 }));
        self.out.columns_on(story)
    }

    /// How footnotes are numbered.
    fn options(&mut self, data: &[u8]) {
        let flags = data.get(9).copied().unwrap_or(0);
        let kind = match flags >> 1 & 3 {
            1 => NumberKind::Signs,
            2 => NumberKind::LowerLetter,
            _ => NumberKind::Decimal,
        };
        let again = if flags & 1 != 0 { NumbersAgain::Page } else { NumbersAgain::Never };
        let numbers = &mut self.out.document.footnotes;
        if (numbers.kind, numbers.again) == (kind, again) {
            return;
        }
        if self.out.document.notes.iter().any(|note| note.kind == NoteKind::Footnote) {
            self.out.lose(What::Note, How::Approximated);
        } else {
            (numbers.kind, numbers.again) = (kind, again);
        }
    }

    fn band(&mut self, which: u8, data: &[u8], depth: usize) -> Result<(), Error> {
        // What it was before comes first: the pages that it is on, its height, and its text with its length.
        const HEAD: usize = 9;
        const RECORD: usize = 7;
        let old = usize::from(word(data, HEAD + 5).unwrap_or(0));
        let new = data.get(HEAD + RECORD + old..).unwrap_or_default();
        let pages = match new.first() {
            // All, those with an odd number, and those with an even one.
            Some(3) => 1,
            Some(2) => 2,
            Some(1) => 4,
            _ => 0,
        };
        let blocks = match new.get(RECORD..) {
            Some(text) if pages != 0 => self.story(text, Kind::Other, None, depth)?,
            _ => Vec::new(),
        };
        // Some have a height that no page has.
        let height = long(new, 1).map_or(0, units).saturating_sub(APART);
        let height =
            if (0..6 * 1200).contains(&height) { height } else { pages::height(&blocks, &self.out.document) };
        let band = (!pages::is_blank(&blocks)).then(|| Band::new(pages, height, blocks));
        self.out.pages.next.bands[usize::from(which)] = band;
        Ok(())
    }

    fn note(&mut self, which: u8, data: &[u8], story: &mut Story, depth: usize) -> Result<(), Error> {
        if story.kind == Kind::Note {
            self.out.lose(What::Note, How::Dropped);
            return Ok(());
        }
        let kind = if which == 0 { NoteKind::Footnote } else { NoteKind::Endnote };
        // How long what comes before the text is differs. The text starts with a code that says that it does.
        let starts = |&at: &usize| matches!(codes(&data[at..]).next(), Some((_, Code::Group(0xdc, 19, _))));
        let start = (0..data.len().min(256)).find(starts);
        let blocks = self.story(start.map_or(&[], |at| &data[at..]), Kind::Note, None, depth)?;
        self.out.note(kind, blocks, story)
    }

    /// The lines around paragraphs, and what is behind them or behind letters.
    fn around(&mut self, which: u8, data: &[u8], story: &mut Story) {
        let Some(around) = around(data) else { return };
        if which == 0 {
            if around.borders.is_some() {
                self.out.lose(What::CharacterFormat, How::Dropped);
            }
            story.state.more.background = around.fill;
            story.dress = None;
        } else {
            let is_there = around != boxes::Around::default();
            story.state.more.around = is_there.then(|| Rc::new((around.borders, around.fill)));
        }
    }

    /// A box with a picture, a text or a formula.
    fn a_box(&mut self, which: u8, data: &[u8], story: &mut Story, depth: usize) -> Result<(), Error> {
        let Some(new) = NewBox::new(data) else {
            self.out.lose(What::Damage, How::Dropped);
            return Ok(());
        };
        // Places in it are counted from its own edge.
        let edges = [0, if new.width > 0 { new.width } else { 6 * HALF_INCH }];
        let text = new.rest.get(2..).unwrap_or_default();
        let text = &text[..text.len().min(word(new.rest, 0).unwrap_or(0).into())];
        match (which, self.picture(new.number)?) {
            (2, _) if !text.is_empty() => {
                self.out.begin(story)?;
                story.open.is_box = new.is_letter;
                if !new.is_letter {
                    self.out.lose(What::Object, How::Replaced);
                }
                let blocks = self.story(text, Kind::Other, Some(edges), depth)?;
                story.after.extend(blocks);
            }
            (4, _) => {
                // As it was typed.
                self.out.lose(What::Object, How::Replaced);
                self.letters(&letters_of(new.rest), story)?;
            }
            (0 | 1 | 3, Some(picture)) => {
                if !new.is_letter {
                    self.out.lose(What::Picture, How::Approximated);
                }
                let mut placed = PlacedPicture::new(picture);
                let side = |i: usize| (new.size[i] > 0).then_some(length(new.size[i]));
                (placed.width, placed.height) = (side(0), side(1));
                self.out.show(story, InlineKind::Picture(placed))?;
            }
            (0, None) => self.out.lose(What::Picture, How::Dropped),
            _ => self.out.lose(What::Object, How::Dropped),
        }
        if !new.caption.is_empty() {
            self.out.begin(story)?;
            let blocks = self.story(new.caption, Kind::Other, Some(edges), depth)?;
            story.after.extend(blocks);
        }
        Ok(())
    }

    /// The picture with this number in the file.
    fn picture(&mut self, number: u16) -> Result<Option<PictureId>, Error> {
        let parts = self.parts;
        self.out.budget.work(1 + parts.resources.len())?;
        for kind in [b"PICT", b"WBOX"] {
            if let Some(data) = parts.resource(kind, number)
                && let Some(kind) = picture_kind(data)
            {
                return self.out.picture(number, kind, &[data]).map(Some);
            }
        }
        Ok(None)
    }

    // Tables.

    fn table(&mut self, data: &[u8], story: &mut Story) -> Result<(), Error> {
        let Some(mut definition) = table::definition(data) else {
            self.out.lose(What::Damage, How::Dropped);
            return Ok(());
        };
        self.out.budget.memory(size_of_val(&definition.columns[..]))?;
        if matches!(story.frames.last(), Some(Frame::Table { .. })) {
            // Where nothing is in the table yet it is only defined again.
            self.end_table(story)?;
        }
        self.out.start_frame(story)?;
        let edges = self.out.room(story, &story.state).edges;
        let width = definition.width(0, definition.columns.len());
        definition.left = match definition.alignment {
            Alignment::Right => edges[1].saturating_sub(width),
            Alignment::Center => {
                edges[0].saturating_add(edges[1].saturating_sub(edges[0]).saturating_sub(width) / 2)
            }
            _ if definition.left > 0 => definition.left,
            _ => edges[0],
        };
        let before = std::mem::take(&mut story.blocks);
        let table = Box::new(TableFrame::new(Rc::new(definition), edges[0]));
        story.frames.push(Frame::Table { table, before, alignment: story.state.alignment });
        self.cell(true, story)
    }

    /// The table ends, if there is one.
    fn end_table(&mut self, story: &mut Story) -> Result<(), Error> {
        self.at = None;
        let Some(at) = story.frames.iter().rposition(|frame| matches!(frame, Frame::Table { .. })) else {
            return Ok(());
        };
        // What the last code said goes on to hold after it.
        let alignment = story.state.alignment;
        while story.frames.len() > at {
            self.cover(story)?;
            self.out.end_frame(story)?;
        }
        story.state.alignment = alignment;
        Ok(())
    }

    /// Puts the cells in the row that the file does not have.
    fn cover(&mut self, story: &mut Story) -> Result<(), Error> {
        if matches!(story.frames.last(), Some(Frame::Table { .. })) {
            self.out.close_cell(story)?;
        }
        let Some(Frame::Table { table, .. }) = story.frames.last_mut() else { return Ok(()) };
        let count = table.cover();
        self.out.budget.memory(count * size_of::<(Cell, CellLines, Block)>())
    }

    /// A cell starts, and a row with it or not.
    fn cell(&mut self, is_row: bool, story: &mut Story) -> Result<(), Error> {
        self.at = None;
        self.cover(story)?;
        if is_row && let Some(Frame::Table { table, .. }) = story.frames.last_mut() {
            self.out.budget.memory(size_of::<Row>())?;
            table.end_row();
            self.cover(story)?;
        }
        let Some(Frame::Table { table, .. }) = story.frames.last_mut() else {
            // Without a table it is only text that starts somewhere else.
            self.out.lose(What::Table, How::Dropped);
            return self.out.close_any(story);
        };
        let from = table.row.columns;
        if from >= table.definition.columns.len() && is_row || from >= MOST_COLUMNS {
            // Cells from above take all of the row.
            return Ok(());
        }
        let definition = table.definition.clone();
        table.row.lines.push(CellLines { from, to: from + 1, is_below: false, sides: Sides::default() });
        table.row.columns = from + 1;
        let width = length(definition.width(from, 1));
        table.start_cell(from, Cell { width, fill: definition.fill, ..Cell::default() });
        Ok(())
    }

    /// What a code says of the cell that the text is in, or of its row.
    fn cell_says(&mut self, which: u8, data: &[u8], story: &mut Story) {
        let Some(Frame::Table { table, .. }) = story.frames.last_mut() else { return };
        match which {
            2 => table.grow(word(data, 0).unwrap_or(0), word(data, 2).unwrap_or(0)),
            3..=10 => {
                let Some(CellLines { sides, .. }) = table.row.lines.last_mut() else { return };
                let side = match (which - 3) & 3 {
                    0 => &mut sides.top,
                    1 => &mut sides.left,
                    2 => &mut sides.bottom,
                    _ => &mut sides.right,
                };
                if which < 7 {
                    *side = Some(table::line(data.first().copied().unwrap_or(0), Rgb::BLACK));
                } else if let (Some(Some(line)), Some(color)) = (side, state::color(data, 0)) {
                    line.color = state::ink(color);
                }
            }
            11 => {
                let is_on = data.get(6).is_some_and(|flags| flags & 1 != 0);
                if let Some(cell) = table.cell().filter(|_| is_on) {
                    cell.fill = table::fill(data, 0);
                }
            }
            13 => {
                if let Some(cell) = table.cell() {
                    cell.align = match data.first() {
                        Some(1) => VerticalAlign::Middle,
                        Some(2) => VerticalAlign::Bottom,
                        _ => VerticalAlign::Top,
                    };
                }
            }
            15 => table.row.height = table::height(data),
            _ => {}
        }
    }
}
