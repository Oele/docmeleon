//! From a WordPerfect file to a document.

mod boxes;
mod fonts;
mod state;
mod styles;
mod table;

use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::sync::Arc;

use docmeleon_core::{Error, How, Limits, Losses, Place as Where, What};
use docmeleon_packing::wordperfect::{Version, combining, text_of};
use docmeleon_text::*;

use super::codes::{Code, Group, codes};
use super::file::{File, Parts};
use super::packets::{self, number, word};
use crate::build::pages::{self, Band, MarginCounts};
use crate::build::state::{BaseFont, HALF_INCH, REDLINE, Ruler, State, length};
use crate::build::story::{Columns as Defined, Edges, Jump, Kind, Story};
use crate::build::table::{CellLines, Definition, Frame, TableFrame};
use crate::build::{Builder, not_with_next};
use boxes::{Content, NewBox};
use styles::OpenItem;
use table::NewCell;

/// The letters that have a byte of their own.
pub(super) const LETTERS: [&str; 32] = [
    "å", "Å", "æ", "Æ", "ä", "Ä", "á", "à", "â", "ã", "Ã", "ç", "Ç", "ë", "é", "É", "è", "ê", "í", "ñ", "Ñ",
    "ø", "Ø", "õ", "Õ", "ö", "Ö", "ü", "Ü", "ú", "ù", "ß",
];

/// The size of letters if a file says none: 12 points, in 3600ths of an inch.
const USUAL: u16 = 600;

/// Reads the document in a file, and says what of it the document does not have.
pub fn read(file: &File<'_>, limits: &Limits) -> Result<(Document, Losses), Error> {
    let parts = file.parts(limits)?;
    let mut fonts = HashMap::new();
    let initial = parts.packets.iter().find(|packet| packet.kind == packets::INITIAL_FONT);
    let font = initial.and_then(|packet| packet.children().next()).unwrap_or(0);
    let size = initial.and_then(|packet| word(packet.after_children(), 0)).filter(|&size| size > 0);
    let (name, flags) = font_of(&parts, &mut fonts, font);
    let state = State {
        alignment: Alignment::Left,
        ..State::new(BaseFont::new(name, size.unwrap_or(USUAL), flags), Ruler::plain(true))
    };
    let mut reader = Reader {
        parts: &parts,
        fonts,
        definition: None,
        ends: HashMap::new(),
        delayed: HashSet::new(),
        paired: Vec::new(),
        defined: None,
        outlines: HashMap::new(),
        item: None,
        before: None,
        out: Builder::new(state, limits),
    };
    for _ in 0..parts.damaged {
        reader.out.losses.add(What::Damage, How::Dropped, Where::Document);
    }
    reader.document()?;
    let mut fonts: Vec<_> = reader.fonts.iter().map(|(&number, font)| (number, font.0.clone())).collect();
    fonts.sort_unstable();
    for (number, name) in fonts {
        let packet = parts.packet(number, packets::FONT);
        let family = packet.map_or(FontFamily::Unknown, |packet| fonts::family_of(&packet.data));
        reader.out.know_font(name.as_ref(), family)?;
    }
    Ok((reader.out.document, reader.out.losses))
}

/// The family and the flags of a font, by the number of its packet.
fn font_of(
    parts: &Parts<'_>,
    known: &mut HashMap<u16, (Option<Arc<str>>, u8)>,
    number: u16,
) -> (Option<Arc<str>>, u8) {
    let read =
        || parts.packet(number, packets::FONT).map(|packet| fonts::font(&packet.data)).unwrap_or_default();
    known.entry(number).or_insert_with(read).clone()
}

struct Reader<'p> {
    parts: &'p Parts<'p>,
    /// The fonts that codes have named.
    fonts: HashMap<u16, (Option<Arc<str>>, u8)>,
    /// The last table that was defined.
    definition: Option<Definition>,
    /// Where text ends that was taken out but can still be put back, by its number, for the text that is being read.
    ends: HashMap<[u8; 2], usize>,
    /// The packets with codes for a later page of which the text has the codes too, there where they start to hold.
    delayed: HashSet<u16>,
    /// The bookmarks that have started and not ended.
    paired: Vec<Arc<str>>,
    /// The packet of the outline that was defined last.
    defined: Option<u16>,
    /// The outlines that numbers in the text are of, by that packet and their own numbers.
    outlines: HashMap<(Option<u16>, u16), Option<u32>>,
    /// The number that has started in the text and not ended.
    item: Option<OpenItem>,
    /// The packet of a style that puts something before its paragraph, and the first of the paragraph's inlines that is so.
    before: Option<(u16, usize)>,
    out: Builder,
}

/// Up to where a text does not count.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Skip {
    /// It was taken out.
    TakenOut([u8; 2]),
    /// It only shows what a code before it means.
    Shown(u8, u8),
    /// This byte ends it.
    Byte(u8),
}

impl Skip {
    fn ends_at(self, code: &Code<'_>) -> bool {
        match (self, code) {
            (Skip::TakenOut(number), Code::Fixed(0xf1, [1, rest @ ..])) => rest == number,
            (Skip::Shown(group, which), Code::Group(end)) => (group, which) == (end.group, end.which),
            (Skip::Byte(byte), Code::Single(end)) => byte == *end,
            _ => false,
        }
    }
}

impl<'p> Reader<'p> {
    fn document(&mut self) -> Result<(), Error> {
        let parts = self.parts;
        let text = &parts.text[..];
        let mut story = Story::new(Kind::Main, self.out.first.clone(), None);
        // The style that all text starts with stands before it, and its codes in it.
        let at = self.initial_codes(text, &mut story)?;
        self.out.first = State { is_block: false, ..story.state.clone() };
        self.out.document.default_chars = self.out.first.chars();
        self.out.document.default_paras = self.out.first.paras();
        self.out.edges = self.look_ahead(&text[at..]);
        story.dress = None;

        self.text(&text[at..], &mut story, 0)?;
        self.out.finish(&mut story)?;
        self.out.end(story.blocks)?;
        self.info()
    }

    /// Reads the codes before the text, and gives the place where the text starts: at its first letter, line or table.
    fn initial_codes(&mut self, text: &[u8], story: &mut Story) -> Result<usize, Error> {
        let mut skip = None;
        for (at, code) in codes(text) {
            self.out.budget.work(1 + code.len())?;
            if skip.is_some_and(|skip: Skip| skip.ends_at(&code)) {
                skip = None;
                continue;
            }
            match code {
                _ if skip.is_some() => {}
                Code::Fixed(0xf1, [0, rest @ ..]) => {
                    skip = rest.first_chunk().map(|&number| Skip::TakenOut(number))
                }
                Code::Fixed(0xf1, _) => {}
                // Fonts, margins, tab stops, and what else holds from a place on. Pages take theirs in the text.
                Code::Group(group) if !group.is_ignored() && self.holds_on(&group, story) => {}
                Code::Group(Group { group: 0xd1 | 0xd6 | 0xdd | 0xe2, .. }) => {}
                Code::Group(Group { group: 0xd4, which: 0x5f, .. }) => {}
                _ => return Ok(0),
            }
            // It ends with the initial style if there is one.
            if matches!(code, Code::Group(Group { group: 0xdd, which: 0x0b, .. })) {
                return Ok(at + code.len());
            }
        }
        Ok(0)
    }

    /// Goes through the text for what has to be known before it is read. It gives the margins that most letters have.
    fn look_ahead(&mut self, text: &[u8]) -> [i32; 2] {
        let mut counts = MarginCounts::default();
        let mut now = self.out.first.margins;
        for (_, code) in codes(text) {
            match code {
                Code::Letters(letters) => counts.add(now, letters.len()),
                // Letters that ASCII does not have, and the hyphen.
                Code::Single(0x01..=0x20 | 0x84) | Code::Fixed(0xf0, _) => counts.add(now, 1),
                Code::Group(Group { group: 0xd1, which: 0x16, data, .. }) => {
                    self.delayed.extend(word(data, 1));
                }
                Code::Group(group) if group.group == 0xd2 && group.which < 2 && !group.is_ignored() => {
                    now[usize::from(group.which)] = number(group.data, 0);
                }
                _ => {}
            }
        }
        counts.most().unwrap_or(self.out.first.margins)
    }

    fn info(&mut self) -> Result<(), Error> {
        let Some(summary) = self.parts.packets.iter().find(|packet| packet.kind == packets::SUMMARY) else {
            return Ok(());
        };
        let mut rest = &summary.data[..];
        let mut info = Info::default();
        while let Some(len) = word(rest, 0).map(usize::from).filter(|&len| len >= 6) {
            let (field, after) = rest.split_at(len.min(rest.len()));
            rest = after;
            self.out.budget.work(len)?;
            // Its name comes before what is in it.
            let data = field.get(6..).unwrap_or_default();
            let data = data.get(2 * packets::words(data).count() + 2..).unwrap_or_default();
            if word(field, 4).unwrap_or(0) & IS_DATE != 0 {
                if data.iter().any(|&byte| byte != 0) {
                    self.out.losses.add(What::Info, How::Dropped, Where::Document);
                }
                continue;
            }
            let mut text = String::new();
            for [character, set] in packets::words(data) {
                match (character, set) {
                    // Ends of lines, and other codes of one byte.
                    (0xcc | 0xcf | 0x0a | 0x0d, 0 | 0xff) => text.push('\n'),
                    _ => match text_of(set, character, Version::Six) {
                        Some(letter) => text.push_str(letter),
                        None => self.out.losses.add(What::Character, How::Dropped, Where::Document),
                    },
                }
            }
            if data.is_empty() || text.is_empty() {
                continue;
            }
            self.out.budget.memory(text.len())?;
            let place = match word(field, 2).unwrap_or(0) {
                packets::NAME => &mut info.title,
                packets::SUBJECT => &mut info.subject,
                packets::AUTHOR => &mut info.author,
                packets::KEYWORDS => &mut info.keywords,
                packets::COMMENTS => &mut info.comment,
                packets::ABSTRACT if info.comment.is_none() => &mut info.comment,
                _ => {
                    self.out.losses.add(What::Info, How::Dropped, Where::Document);
                    continue;
                }
            };
            *place = Some(text);
        }
        self.out.document.info = info;
        Ok(())
    }

    /// Reads codes into a text.
    fn text(&mut self, text: &[u8], story: &mut Story, depth: usize) -> Result<(), Error> {
        self.out.budget.depth(depth)?;
        // Text that was taken out ends where it says, and if it does not it was not taken out.
        let ends = codes(text).filter_map(|(at, code)| match code {
            Code::Fixed(0xf1, [1, rest @ ..]) => rest.first_chunk().map(|&number| (number, at)),
            _ => None,
        });
        let before = std::mem::replace(&mut self.ends, ends.collect());
        self.out.budget.memory(self.ends.len() * size_of::<([u8; 2], usize)>())?;
        let mut skip: Option<Skip> = None;
        for (at, code) in codes(text) {
            self.out.budget.work(1 + code.len())?;
            if let Some(until) = skip {
                if until.ends_at(&code) {
                    skip = None;
                }
                continue;
            }
            skip = self.code(at, code, story, depth)?;
        }
        self.ends = before;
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

    /// The first text of a packet.
    fn text_in(&self, number: u16) -> Option<&'p [u8]> {
        self.parts.packet(number, packets::TEXT)?.texts().next()
    }

    fn code(
        &mut self,
        at: usize,
        code: Code<'_>,
        story: &mut Story,
        depth: usize,
    ) -> Result<Option<Skip>, Error> {
        match code {
            Code::Letters(letters) => {
                // They are ASCII.
                self.out.letters(story, std::str::from_utf8(letters).unwrap_or_default())?;
            }
            Code::Single(byte) => return self.single(byte, story),
            // It fills up, at the end of some texts.
            Code::Stray(0) => {}
            Code::Stray(_) => self.out.lose(What::Damage, How::Dropped),
            Code::Fixed(0xf1, [0, rest @ ..]) => {
                let number = rest.first_chunk().copied().unwrap_or_default();
                if self.ends.get(&number).is_some_and(|&end| end > at) {
                    return Ok(Some(Skip::TakenOut(number)));
                }
            }
            Code::Fixed(code, data) => self.fixed(code, data, story)?,
            Code::Group(group) if group.is_ignored() => {}
            Code::Group(group) => return self.group(&group, story, depth),
        }
        Ok(None)
    }

    fn single(&mut self, byte: u8, story: &mut Story) -> Result<Option<Skip>, Error> {
        match byte {
            0x01..=0x20 => self.out.letters(story, LETTERS[usize::from(byte) - 1])?,
            0x80 => self.out.letters(story, " ")?,
            0x81 => self.out.letters(story, "\u{a0}")?,
            0x82 => self.out.letters(story, "\u{ad}")?,
            0x83 => {
                self.out.letters(story, "\u{ad}")?;
                story.open.end_line();
            }
            0x84 => self.out.letters(story, "-")?,
            // A hyphen that WordPerfect put there itself, at the end of a line.
            0x85 => story.open.end_line(),
            // A place where a line may end.
            0x86 | 0x9a => self.out.letters(story, "\u{200b}")?,
            // It is not shown where it stands, which is at the start of a page.
            0x87 => self.line_end(&Group { which: 0x04, ..Group::default() }, story)?,
            0x8d => return Ok(Some(Skip::Byte(0x8e))),
            // Codes for working out numbers.
            0x91..=0x97 => self.out.lose(What::Field, How::Dropped),
            // They mean the same as those of the group for line ends, which go the other way.
            0xb4..=0xcf => self.line_end(&Group { which: 0xd0 - byte, ..Group::default() }, story)?,
            // Marks for the program itself.
            _ => {}
        }
        Ok(None)
    }

    /// The end of a line, a column or a page, or the start of a cell.
    fn line_end(&mut self, group: &Group<'_>, story: &mut Story) -> Result<(), Error> {
        let which = group.which;
        match which {
            0x01..=0x03 => self.out.soft_return(story)?,
            // A new line in the same paragraph.
            0x14..=0x16 if table::embedded(group.data).first() == Some(&IN_PARAGRAPH) => {
                self.out.put(story, InlineKind::LineBreak)?;
                story.open.end_line();
            }
            // Without a space at that place: after a hyphen or a tab, or in the middle of a word.
            0x14..=0x16 => story.open.end_line(),
            0x04..=0x06 | 0x17..=0x19 => {
                self.out.close(story)?;
                story.is_new_line = true;
            }
            0x07 | 0x08 | 0x1a | 0x1b => return self.out.hard_page(story),
            0x09 | 0x1c => return self.out.new_page(story),
            0x0a => self.cell(false, group, story)?,
            0x0b..=0x10 => {
                self.cell(true, group, story)?;
                // After a hard page.
                story.open.starts_page = which >= 0x0e && !story.frames.is_empty();
            }
            0x11..=0x13 => {
                if let Some(at) = story.frames.iter().rposition(|frame| matches!(frame, Frame::Table { .. }))
                {
                    while story.frames.len() > at {
                        self.out.end_frame(story)?;
                    }
                }
            }
            _ => {}
        }
        // A page ends here by itself.
        if story.kind == Kind::Main && matches!(which, 0x03 | 0x06 | 0x0d | 0x13 | 0x16 | 0x19) {
            self.out.pages.flow();
        }
        Ok(())
    }

    fn fixed(&mut self, code: u8, data: &[u8], story: &mut Story) -> Result<(), Error> {
        match (code, data) {
            (0xf0, &[character, set]) => match text_of(set, character, Version::Six) {
                Some(letter) => self.out.letters(story, letter)?,
                None => {
                    self.out.lose(What::Character, How::Replaced);
                    self.out.letters(story, "\u{fffd}")?;
                }
            },
            (0xf2 | 0xf3, &[attribute]) if attribute & 0x80 == 0 => {
                let Some(bit) = 1u16.checked_shl(attribute.into()) else {
                    // It blinks, or its colours are the other way round.
                    if code == 0xf2 {
                        self.out.lose(What::CharacterFormat, How::Dropped);
                    }
                    return Ok(());
                };
                if bit == REDLINE && code == 0xf2 {
                    self.out.lose(What::Revision, How::Dropped);
                }
                let attributes = story.state.attributes;
                story.state.attributes = if code == 0xf2 { attributes | bit } else { attributes & !bit };
                story.dress = None;
            }
            (0xfb, data) => {
                story.state.more.background = packets::color(data, 0).map(docmeleon_core::Color::Rgb);
                story.dress = None;
            }
            (0xfc, _) => {
                story.state.more.background = None;
                story.dress = None;
            }
            _ => {}
        }
        Ok(())
    }

    /// Takes over what a code says, if it is one of those that hold for the text or the paragraphs after it.
    fn holds_on(&mut self, group: &Group<'_>, story: &mut Story) -> bool {
        let data = group.data;
        match (group.group, group.which) {
            (0xd4, 0x1a) => {
                let (name, flags) = font_of(self.parts, &mut self.fonts, group.packet(0));
                // It says the size that the printer has, and the one before it what was asked for: that may be a bit more.
                let now = story.state.font.size;
                let size = word(data, 6).filter(|&size| size > 0 && size.abs_diff(now) > 3).unwrap_or(now);
                story.state.font = Rc::new(BaseFont::new(name, size, flags));
            }
            (0xd4, 0x1b) => {
                let font = &story.state.font;
                let size = word(data, 0).filter(|&size| size > 0).unwrap_or(font.size);
                story.state.font = Rc::new(BaseFont::new(font.name.clone(), size, font.flags));
            }
            (0xd3, 0x05) if data.first() == Some(&4) => {
                self.out.lose(What::ParagraphFormat, How::Approximated);
                story.state.alignment = Alignment::Justify;
            }
            (0xd3, 0x0f) => story.state.more.around = self.around(group),
            _ if state::change(&mut story.state, group) => {}
            _ => return false,
        }
        story.dress = None;
        true
    }

    /// The lines around paragraphs, and what is behind them.
    fn around(&mut self, group: &Group<'_>) -> Option<Rc<(Option<Borders>, Option<docmeleon_core::Color>)>> {
        let borders = table::border(self.parts, group.packet(0));
        let borders =
            borders.filter(|borders| borders.sides != Sides::default() || borders.between.is_some());
        let fill = table::fill(self.parts, group.packet(1));
        (borders.is_some() || fill.is_some()).then(|| Rc::new((borders, fill)))
    }

    fn group(&mut self, group: &Group<'_>, story: &mut Story, depth: usize) -> Result<Option<Skip>, Error> {
        if self.holds_on(group, story) {
            return Ok(None);
        }
        let data = group.data;
        let first = data.first().copied().unwrap_or(0);
        let which = group.which;
        match (group.group, which) {
            (0xd0, _) => self.line_end(group, story)?,
            (0xd1, _) => self.page(group, story),
            (0xd2, 0x02) => self.columns(data, story)?,
            // The lines between columns.
            (0xd2, 0x03) if [0, 1].iter().any(|&i| group.packet(i) != 0) => {
                self.out.lose(What::Section, How::Dropped);
            }
            (0xd3, 0x12) if data.get(7).is_some_and(|flags| flags & 1 != 0) => {
                self.out.lose(What::Section, How::Dropped);
            }
            (0xd3, 0x13) if story.kind == Kind::Main => {
                if first < 2 {
                    self.out.pages.is_odd = Some(first == 1);
                }
            }
            // The first letter is a large one.
            (0xd3, 0x17) => self.out.lose(What::ParagraphFormat, How::Dropped),
            (0xd4, _) => return self.character(group, story, depth),
            // What a reference to another place shows is text here.
            (0xd5, _) if which.is_multiple_of(2) => self.out.lose(What::Field, How::Replaced),
            (0xd6, 0..=3) => self.band(group, story, depth)?,
            (0xd6, _) => self.out.lose(What::Header, How::Dropped),
            (0xd7, 0 | 2) => {
                self.note(group, story, depth)?;
                return Ok(Some(Skip::Shown(0xd7, which + 1)));
            }
            (0xd8 | 0xd9, _) => self.numbers(group, story),
            (0xda, _) if which.is_multiple_of(2) => {
                let kind = match which {
                    0x04 => InlineKind::Field(Field { kind: FieldKind::PageNumber, result: Vec::new() }),
                    0x14 => InlineKind::Field(Field { kind: FieldKind::PageCount, result: Vec::new() }),
                    0x0e | 0x10 if story.kind == Kind::Note => InlineKind::NoteNumber,
                    0x0c => {
                        self.number_starts(first, story);
                        return Ok(None);
                    }
                    _ => {
                        self.out.lose(What::Field, How::Replaced);
                        return Ok(None);
                    }
                };
                story.open.has_text = true;
                self.out.put(story, kind)?;
                return Ok(Some(Skip::Shown(0xda, which + 1)));
            }
            (0xda, 0x0d) => self.number_ends(story),
            (0xd3, 0x0e) => self.defined = Some(group.packet(0)),
            (0xdd, _) => self.style(group, story)?,
            (0xde, _) => self.out.lose(What::Field, How::Dropped),
            (0xdf, 0..=2) => self.a_box(group, story, depth)?,
            (0xdf, 3) => match boxes::rule(self.parts, group) {
                Some(rule) => self.out.rule(rule, story),
                None => self.out.lose(What::Object, How::Dropped),
            },
            (0xdf, _) => self.out.lose(What::Object, How::Dropped),
            (0xe0, _) => self.tab(which, group.rest, story)?,
            // What another program gives, and what only one kind of computer has.
            (0xe1, 0 | 2 | 4) => self.out.lose(What::Field, How::Replaced),
            (0xe1, 7) => self.out.lose(What::Character, How::Dropped),
            (0xd2..=0xe2, _) => {}
            _ => self.out.lose(What::Unknown, How::Dropped),
        }
        Ok(None)
    }

    /// The codes that WordPerfect calls those of characters.
    fn character(
        &mut self,
        group: &Group<'_>,
        story: &mut Story,
        depth: usize,
    ) -> Result<Option<Skip>, Error> {
        let data = group.data;
        match group.which {
            0x05 if data.first().is_some_and(|flags| flags & 1 == 0) => {
                self.out.move_down(packets::signed(data, 1), story);
            }
            // Text at a place of its own.
            0x04 | 0x05 => self.out.lose(What::ParagraphFormat, How::Dropped),
            // Marks for an index, a table of contents, a list or a reference.
            0x06..=0x08 | 0x0a | 0x0c => self.out.lose(What::Bookmark, How::Dropped),
            0x09 | 0x0e => self.out.lose(What::Object, How::Dropped),
            0x15 => self.out.lose(What::Own, How::Dropped),
            // Pairs of letters that come closer, and how wide letters and spaces are, in percents.
            0x16 if data.first().is_some_and(|on| on & 1 != 0) => {
                self.out.lose(What::CharacterFormat, How::Dropped);
            }
            0x17 => self.out.lose(What::CharacterFormat, How::Dropped),
            0x23 if [0, 2].iter().any(|&at| !matches!(number(data, at), 0 | 100)) => {
                self.out.lose(What::CharacterFormat, How::Dropped);
            }
            0x1d => self.out.lose(What::Comment, How::Dropped),
            // So many lines from here on stay on one page.
            0x1f => story.is_held = data.first().is_some_and(|&lines| lines > 0),
            0x20 => {
                self.out.begin(story)?;
                story.open.has_text = true;
                story.open.close_date();
                story.open.date = Some(story.open.inlines.len());
                let field = Field { kind: FieldKind::Date, result: Vec::new() };
                self.out.put(story, InlineKind::Field(field))?;
            }
            // What it shows was the date when the file was saved.
            0x21 => story.open.close_date(),
            0x25 => self.bookmark(group, story)?,
            0x26 => story.state.is_block = true,
            0x27 => {
                story.state.is_block = false;
                if story.open.state.is_none() {
                    // What comes next is not with the last one.
                    not_with_next(story.blocks.last_mut().map(std::slice::from_mut).unwrap_or_default());
                }
            }
            0x29 => {
                // Characters on top of each other.
                let mut out = String::new();
                let mut marks = String::new();
                for [character, set] in packets::words(data) {
                    match combining(set, character, Version::Six) {
                        Some(mark) => marks.push_str(mark),
                        None => out.push_str(text_of(set, character, Version::Six).unwrap_or("\u{fffd}")),
                    }
                }
                if out.chars().count() != 1 {
                    self.out.lose(What::Character, How::Approximated);
                }
                out += &marks;
                if !out.is_empty() {
                    self.out.letters(story, &out)?;
                }
            }
            0x2a => self.definition = Some(table::definition(self.parts, group)),
            0x2c => {
                if let Some(definition) = &mut self.definition
                    && definition.columns.len() < MOST_COLUMNS
                {
                    definition.columns.push(table::column(data));
                }
            }
            0x2e => self.out.lose(What::Field, How::Replaced),
            0x32 => self.item_starts(data, story)?,
            0x33 => self.item_ends(story)?,
            0x34 => self.link(group, story)?,
            0x37 => self.out.end_link(story)?,
            0x46 => {
                if let Some(text) = self.text_in(group.packet(0)) {
                    // What a paragraph starts with is not hidden.
                    self.out.begin(story)?;
                    story.state.more.is_hidden = true;
                    story.dress = None;
                    self.text(text, story, depth + 1)?;
                    story.state.more.is_hidden = false;
                    story.dress = None;
                }
            }
            // What was put in or taken out while someone reviewed the text.
            0x56 | 0x58 => self.out.lose(What::Revision, How::Dropped),
            _ => {}
        }
        Ok(None)
    }

    /// The codes for pages.
    fn page(&mut self, group: &Group<'_>, story: &mut Story) {
        if story.kind != Kind::Main {
            return;
        }
        let data = group.data;
        let first = data.first().copied().unwrap_or(0);
        let next = &mut self.out.pages.next;
        match group.which {
            0x00 => next.top = number(data, 0),
            0x01 => next.bottom = number(data, 0),
            // In the middle of a page it does nothing.
            0x02 => {
                if self.out.pages.is_fresh() {
                    self.out.pages.kept_away |= first & 0x3f;
                }
            }
            0x03 => {
                next.number = match data.get(7) {
                    Some(&place @ 0..=8) => place,
                    Some(9) => 4,
                    Some(10) => 8,
                    _ => 0,
                };
            }
            0x04 | 0x05 => {
                let align = if first & 1 != 0 { VerticalAlign::Middle } else { VerticalAlign::Top };
                if group.which == 5 {
                    next.align = align;
                } else if align != next.align {
                    self.out.lose(What::Section, How::Dropped);
                }
            }
            0x0b => {
                let again = if first & 1 != 0 { NumbersAgain::Page } else { NumbersAgain::Never };
                let has_none = self.has_none(NoteKind::Footnote);
                let numbers = &mut self.out.document.footnotes;
                if has_none {
                    numbers.again = again;
                } else if numbers.again != again {
                    self.out.lose(What::Note, How::Approximated);
                }
            }
            0x0f if number(data, 1) != 0 => self.out.lose(What::Section, How::Dropped),
            0x10 if [0, 1].iter().any(|&i| group.packet(i) != 0) => {
                self.out.lose(What::Section, How::Dropped)
            }
            0x11 => {
                let paper = [number(data, 5), number(data, 3)];
                if paper.iter().all(|&side| side >= HALF_INCH) {
                    next.paper = paper;
                }
            }
            0x12 | 0x14 => self.out.lose(What::Section, How::Dropped),
            // What it holds back stands in the text where it starts to hold, if WordPerfect has got that far.
            0x15 if !self.delayed.contains(&group.packet(0)) => self.out.lose(What::Section, How::Dropped),
            0x18 => self.number_style(group.packet(0)),
            0x1a | 0x1b => next.apart[usize::from(group.which - 0x1a)] = number(data, 0),
            _ => {}
        }
    }

    /// What stands around the numbers of pages.
    fn number_style(&mut self, packet: u16) {
        let Some(packet) = self.parts.packet(packet, packets::NUMBER_FORMAT) else { return };
        let mut inlines: Vec<Inline> = Vec::new();
        for [character, set] in packets::words(&packet.data).take(256) {
            let field = match [character, set] {
                [0x20, IS_NUMBER] => Some(FieldKind::PageNumber),
                [0x26, IS_NUMBER] => Some(FieldKind::PageCount),
                // Those of chapters and volumes.
                [_, IS_NUMBER] => {
                    self.out.lose(What::Field, How::Dropped);
                    continue;
                }
                _ => None,
            };
            if let Some(kind) = field {
                inlines.push(Inline::new(InlineKind::Field(Field { kind, result: Vec::new() })));
                continue;
            }
            let text = text_of(set, character, Version::Six).unwrap_or("\u{fffd}");
            match inlines.last_mut() {
                Some(Inline { kind: InlineKind::Text(before), .. }) => before.push_str(text),
                _ => inlines.push(Inline::text(text)),
            }
        }
        if inlines.iter().any(|inline| matches!(inline.kind, InlineKind::Field(_))) {
            self.out.pages.next.number_style = Rc::new(inlines);
        }
    }

    /// Columns start or end.
    fn columns(&mut self, data: &[u8], story: &mut Story) -> Result<(), Error> {
        let kind = data.first().copied().unwrap_or(0);
        let count = usize::from(data.get(5).copied().unwrap_or(0));
        self.out.columns_off(story)?;
        if count < 2 {
            return Ok(());
        }
        // Widths, and between them the room between the columns: in units, or in parts of what is left over.
        let sizes: Vec<(bool, i32)> = data[6..]
            .as_chunks::<3>()
            .0
            .iter()
            .take(2 * count - 1)
            .map(|&[flags, low, high]| (flags & 1 != 0, u16::from_le_bytes([low, high]).into()))
            .collect();
        let margins = self.out.pages.edges(story.state.margins);
        let fixed: i32 = sizes.iter().filter(|size| size.0).map(|size| size.1).sum();
        let left_over = i64::from((margins[1] - margins[0] - fixed).max(0));
        let mut at = margins[0];
        let mut edges: Vec<Edges> = Vec::with_capacity(count);
        for (i, &(is_fixed, size)) in sizes.iter().enumerate() {
            let size = if is_fixed { size } else { ((left_over * i64::from(size) + 0x8000) >> 16) as i32 };
            if i % 2 == 0 {
                edges.push([at, at + size.max(1)]);
            }
            at += size;
        }
        if edges.len() < 2 {
            self.out.lose(What::Damage, How::Dropped);
            return Ok(());
        }
        let columns = Defined { edges, is_parallel: kind & 2 != 0, is_kept: kind & 3 == 3 };
        story.columns = Some(Rc::new(columns));
        self.out.columns_on(story)
    }

    fn band(&mut self, group: &Group<'_>, story: &mut Story, depth: usize) -> Result<(), Error> {
        if story.kind != Kind::Main {
            return Ok(());
        }
        let pages = match group.data.first().copied().unwrap_or(0) & 3 {
            0 => 0,
            1 => 2,
            2 => 4,
            _ => 1,
        };
        let blocks = match self.text_in(group.packet(0)) {
            Some(text) if pages != 0 => self.story(text, Kind::Other, None, depth)?,
            _ => Vec::new(),
        };
        let height = pages::height(&blocks, &self.out.document);
        let band = (!pages::is_blank(&blocks)).then(|| Band::new(pages, height, blocks));
        self.out.pages.next.bands[usize::from(group.which)] = band;
        Ok(())
    }

    fn note(&mut self, group: &Group<'_>, story: &mut Story, depth: usize) -> Result<(), Error> {
        if story.kind == Kind::Note {
            self.out.lose(What::Note, How::Dropped);
            return Ok(());
        }
        let kind = if group.which == 0 { NoteKind::Footnote } else { NoteKind::Endnote };
        let blocks =
            self.story(self.text_in(group.packet(0)).unwrap_or_default(), Kind::Note, None, depth)?;
        self.out.note(kind, blocks, story)
    }

    /// Whether there is no note of this kind yet, so that what a code says of their numbers holds for all.
    fn has_none(&self, kind: NoteKind) -> bool {
        self.out.document.notes.iter().all(|note| note.kind != kind)
    }

    /// The numbers of pages and notes, and how they are written.
    fn numbers(&mut self, group: &Group<'_>, story: &Story) {
        let data = group.data;
        let is_start = group.group == 0xd8;
        let kind = match data.get(1) {
            Some(1) => NumberKind::LowerLetter,
            Some(2) => NumberKind::UpperLetter,
            Some(3) => NumberKind::LowerRoman,
            Some(4) => NumberKind::UpperRoman,
            Some(5) => NumberKind::Signs,
            Some(6) => NumberKind::TwoDigits,
            _ => NumberKind::Decimal,
        };
        match group.which {
            2 if story.kind == Kind::Main => {
                if is_start {
                    self.out.pages.number = Some(u32::from(word(data, 2).unwrap_or(1)));
                } else {
                    self.out.pages.next.numbers = kind;
                }
            }
            7 | 8 => {
                let of = if group.which == 7 { NoteKind::Footnote } else { NoteKind::Endnote };
                let is_first = self.has_none(of);
                let document = &mut self.out.document;
                let numbers = if group.which == 7 { &mut document.footnotes } else { &mut document.endnotes };
                if !is_first {
                    self.out.lose(What::Note, How::Approximated);
                } else if is_start {
                    numbers.start = u32::from(word(data, 2).unwrap_or(1));
                } else {
                    numbers.kind = kind;
                }
            }
            _ => {}
        }
    }

    fn bookmark(&mut self, group: &Group<'_>, story: &mut Story) -> Result<(), Error> {
        let Some(packet) = self.parts.packet(group.packet(0), packets::BOOKMARK) else { return Ok(()) };
        let flags = packet.data.get(2).copied().unwrap_or(0);
        let name = packets::text(packet.data.get(4..).unwrap_or_default());
        // Those that WordPerfect keeps for itself, or that were taken away.
        if name.is_empty() || flags & 0xc0 != 0 {
            return Ok(());
        }
        let name: Arc<str> = name.into();
        let open = self.paired.iter().position(|open| *open == name);
        match (open, flags & 0x10 != 0) {
            (Some(at), true) => {
                self.paired.remove(at);
                self.out.put(story, InlineKind::Bookmark(Bookmark::End(name)))
            }
            (None, true) if group.flags & 7 != 6 => {
                self.out.put(story, InlineKind::Bookmark(Bookmark::Start(name.clone())))?;
                self.paired.push(name);
                Ok(())
            }
            (None, true) => Ok(()),
            (_, false) => {
                self.out.put(story, InlineKind::Bookmark(Bookmark::Start(name.clone())))?;
                self.out.put(story, InlineKind::Bookmark(Bookmark::End(name)))
            }
        }
    }

    /// A link starts, to a bookmark in this file or another.
    fn link(&mut self, group: &Group<'_>, story: &mut Story) -> Result<(), Error> {
        if group.data.first() != Some(&1) {
            // It starts a macro.
            self.out.lose(What::Field, How::Replaced);
            return Ok(());
        }
        let file = self.parts.packet(group.packet(0), packets::FILE_NAME);
        let mut target = file.map(|packet| packets::text(&packet.data)).unwrap_or_default();
        if let Some(mark) = self.parts.packet(group.packet(1), packets::TARGET) {
            let mark = packets::text(&mark.data);
            if !mark.is_empty() {
                target.push('#');
                target.push_str(&mark);
            }
        }
        if target.is_empty() {
            self.out.lose(What::Field, How::Replaced);
            return Ok(());
        }
        self.out.start_link(target, story)
    }

    /// A tab, or a code for text that is in the middle, right or back to the left.
    fn tab(&mut self, which: u8, rest: &[u8], story: &mut Story) -> Result<(), Error> {
        let more = &story.state.more;
        let margins = self.out.room(story, &story.state).margins;
        // The stops go along with the margin of the paragraph.
        let left = margins[0] + more.indents[0];
        let start = left + more.first_line;
        let place = story.open.place(start);
        let ruler = story.state.ruler.clone();
        let leader = if which & 2 != 0 { TabLeader::Dots } else { TabLeader::None };
        // The first place that WordPerfect noted is where the text went on.
        let went = number(rest, 0);
        let next = if went > 0 { went } else { ruler.after(left, place) };
        let middle = (margins[0] + margins[1]) / 2;
        let (kind, target, is_between) = match which & 0xf8 {
            0x00 => {
                let to = if went > 0 && went < place { went } else { ruler.before(left, place) };
                if story.open.has_text {
                    self.out.lose(What::ParagraphFormat, How::Dropped);
                } else {
                    self.out.begin(story)?;
                    story.open.clear_start();
                    story.open.start = Some(to);
                }
                return Ok(());
            }
            0x30 | 0x38 => {
                self.out.begin(story)?;
                if which & 0xf8 == 0x38 {
                    // By as much as it moves the left edge.
                    let from =
                        if story.open.has_text { story.open.left.unwrap_or(margins[0]) } else { place };
                    let more = next - from;
                    story.open.right = story.open.right.saturating_add(more.max(0));
                }
                return self.out.indent(next, leader, story);
            }
            0x40 => (TabKind::Center, middle, true),
            0x48 => (TabKind::Center, place, false),
            0x80 => (TabKind::Right, margins[1], true),
            0x50 | 0x90 | 0xd0 => {
                let kind = match which >> 6 {
                    1 => TabKind::Center,
                    2 => TabKind::Right,
                    _ => TabKind::Decimal,
                };
                // Which of the places it is depends on the version, so it is the one that has a stop.
                let is_stop = |&place: &i32| place > 0 && ruler.stop_at(left, place).is_some();
                let noted = [6, 4, 2, 0].map(|at| number(rest, at)).into_iter().find(is_stop);
                let noted = noted.or_else(|| ruler.next_of(left, place, kind));
                (kind, noted.unwrap_or_else(|| ruler.after(left, place)), false)
            }
            _ => (TabKind::Left, next, false),
        };
        // The code only knows dots.
        let stop = ruler.stop_at(left, target).filter(|stop| stop.kind == kind);
        let leader = stop.map_or(leader, |stop| stop.leader);
        self.out.jump(Jump { at: 0, kind, target, leader, is_between }, story)
    }

    /// A box with a picture, a text or a formula.
    fn a_box(&mut self, group: &Group<'_>, story: &mut Story, depth: usize) -> Result<(), Error> {
        let new = NewBox::new(self.parts, group);
        let [width, height] = new.size;
        // Places in it are counted from its own edge.
        let edges = [0, if width > 0 { width } else { 6 * HALF_INCH }];
        match new.content {
            Content::Image => match self.picture(new.packet)? {
                Some(picture) => {
                    if !new.is_letter {
                        self.out.lose(What::Picture, How::Approximated);
                    }
                    let size = |n: i32| (n > 0).then(|| length(n));
                    let (width, height) = (size(width), size(height));
                    let placed = PlacedPicture { width, height, ..PlacedPicture::new(picture) };
                    story.open.has_text = true;
                    self.out.put(story, InlineKind::Picture(placed))?;
                }
                None => self.out.lose(What::Picture, How::Dropped),
            },
            Content::Text => {
                self.out.begin(story)?;
                // Like a letter, in a line.
                story.open.is_box = new.is_letter;
                if !new.is_letter {
                    self.out.lose(What::Object, How::Replaced);
                }
                if let Some(text) = self.text_in(new.packet) {
                    let blocks = self.story(text, Kind::Other, Some(edges), depth)?;
                    story.after.extend(blocks);
                }
            }
            Content::Equation => {
                self.out.lose(What::Object, How::Replaced);
                if let Some(text) = self.text_in(new.packet) {
                    self.text(text, story, depth + 1)?;
                }
            }
            Content::Nothing if new.caption != 0 => {}
            _ => self.out.lose(What::Object, How::Dropped),
        }
        if let Some(caption) = self.text_in(new.caption).filter(|text| !text.is_empty()) {
            self.out.begin(story)?;
            let blocks = self.story(caption, Kind::Other, Some(edges), depth)?;
            story.after.extend(blocks);
        }
        Ok(())
    }

    /// The picture of a box, if it is in the file.
    fn picture(&mut self, content: u16) -> Result<Option<PictureId>, Error> {
        let Some(packet) = self.parts.packet(content, packets::CONTENT) else { return Ok(None) };
        let mut children = packet.children();
        let found = children.find_map(|number| {
            let data = &self.parts.packet(number, packets::GRAPHICS)?.data;
            Some((number, data, picture_kind(data)?))
        });
        match found {
            Some((number, data, kind)) => self.out.picture(number, kind, &[data]).map(Some),
            None => Ok(None),
        }
    }

    /// A cell starts, and a row with it or not.
    fn cell(&mut self, is_row: bool, group: &Group<'_>, story: &mut Story) -> Result<(), Error> {
        let new = NewCell::new(group);
        let is_in_table = matches!(story.frames.last(), Some(Frame::Table { .. }));
        if is_in_table {
            self.out.close_cell(story)?;
        } else {
            let Some(mut definition) = self.definition.take().filter(|table| !table.columns.is_empty())
            else {
                // Without a table it is only text that starts somewhere else.
                self.out.lose(What::Table, How::Dropped);
                return self.out.close_any(story);
            };
            self.out.start_frame(story)?;
            let edges = self.out.room(story, &story.state).edges;
            let width = definition.width(0, definition.columns.len());
            definition.left = match definition.alignment {
                Alignment::Right => edges[1] - width,
                Alignment::Center => (edges[0] + edges[1] - width) / 2,
                _ if definition.left > 0 => definition.left,
                _ => edges[0],
            };
            let before = std::mem::take(&mut story.blocks);
            let table = Box::new(TableFrame::new(Rc::new(definition), edges[0]));
            story.frames.push(Frame::Table { table, before, alignment: story.state.alignment });
        }
        let Some(Frame::Table { table, alignment, .. }) = story.frames.last_mut() else { return Ok(()) };
        if is_row || !is_in_table {
            self.out.budget.memory(size_of::<Row>())?;
            table.end_row();
            (table.row.height, table.row.is_heading) = (new.height, new.is_heading);
        }
        let definition = table.definition.clone();
        let from = table.row.columns;
        let own = definition.columns.get(from).copied().unwrap_or_default();
        let place = new.place.unwrap_or(own.place);
        let line = |i: usize, bit: u8| match new.lines[i] {
            0 => (new.bare >> bit & 1 != 0).then_some(None),
            packet => {
                let line = table::line(self.parts, packet);
                Some(line.map(|line| Border { color: new.ink.unwrap_or(line.color), ..line }))
            }
        };
        if from < MOST_COLUMNS {
            table.row.lines.push(CellLines {
                from,
                to: from + new.columns,
                is_below: new.is_below,
                sides: Sides { top: line(0, 2), left: line(1, 0), bottom: line(2, 3), right: line(3, 1) },
            });
        }
        table.row.columns = from + new.columns;
        table.start_cell(
            from,
            Cell {
                width: length(definition.width(from, new.columns)),
                join: match (new.is_below, new.has_more_rows) {
                    (true, _) => CellJoin::WithAbove,
                    (_, true) => CellJoin::First,
                    _ => CellJoin::None,
                },
                borders: Sides::default(),
                fill: table::fill(self.parts, new.pattern).or(new.fill).unwrap_or(definition.fill),
                align: new.align,
                blocks: Vec::new(),
            },
        );
        story.state.cell = new.attributes.unwrap_or(own.attributes);
        story.state.alignment = match place {
            0 => Alignment::Left,
            1 | 4 => Alignment::Justify,
            2 => Alignment::Center,
            3 => Alignment::Right,
            _ => *alignment,
        };
        story.dress = None;
        if place == 5 {
            self.out.lose(What::ParagraphFormat, How::Approximated);
        }
        Ok(())
    }
}

/// In a code for the end of a line: it does not end the paragraph.
const IN_PARAGRAPH: u8 = 0x8d;

/// The kind of a field of the summary that is no text.
const IS_DATE: u16 = 4;

/// In what stands around the number of a page: this is not the set of a character.
const IS_NUMBER: u8 = 0xf9;

/// A table can have so many columns.
const MOST_COLUMNS: usize = 64;

/// What kind of picture this is.
fn picture_kind(data: &[u8]) -> Option<PictureKind> {
    match data {
        [0xff, b'W', b'P', b'C', ..] => Some(PictureKind::Wpg),
        _ => None,
    }
}
