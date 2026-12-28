//! The text: paragraphs, and what is in them. Everything is a character or stands at one, by its place ([MS-DOC] 2.4 and 2.8).

use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::sync::Arc;

use docmeleon_core::{Color, Error, How, Length, What};
use docmeleon_text::{
    Block, Bookmark, Break, Capitals, CharProps, Field, FieldKind, Inline, InlineKind, Note, NoteId,
    NoteKind, Paragraph, Position, Strike, StyleId, StyleKind, Underline,
};

use super::said::{Said, chars, paras};
use super::{Place, Story, USUAL_FONT, Writer, is_sign};
use crate::names::number_of_field;

/// What a text is.
#[derive(Clone, Copy, Debug, Default)]
pub(super) enum Within<'a> {
    /// The main one.
    #[default]
    Main,
    /// A header or a footer.
    Band,
    /// A note, with the mark that it has in the place of a number.
    Note(Option<&'a str>),
}

/// What ends with the last paragraph of some blocks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum End {
    /// Only that itself.
    Paragraph,
    Cell,
    Section,
}

/// The names of places in the file, which have no more than forty letters.
#[derive(Debug, Default)]
pub(super) struct Names {
    known: HashMap<Arc<str>, String>,
    /// In small letters, as capitals make no difference.
    taken: HashSet<String>,
    /// Those of places that are in the file.
    used: HashSet<Arc<str>>,
}

impl Names {
    /// The name in the file.
    fn get(&mut self, name: &str) -> String {
        if let Some(known) = self.known.get(name) {
            return known.clone();
        }
        // Word itself makes names of letters, digits and "_" only, but goes to others too. In a field they have to be one word.
        let is_good = |c: char| !c.is_whitespace() && !c.is_control() && !matches!(c, '"' | '\\');
        let mut new: String = name.chars().map(|c| if is_good(c) { c } else { '_' }).take(40).collect();
        if new.is_empty() {
            new.push('_');
        }
        let start: String = new.chars().take(30).collect();
        let mut n = 1;
        while !self.taken.insert(new.to_lowercase()) {
            n += 1;
            new = format!("{start}_{n}");
        }
        self.known.insert(name.into(), new.clone());
        new
    }
}

/// How text looks, with its style.
struct Looks {
    style: Option<StyleId>,
    /// What it says in the file.
    says: CharProps,
}

/// What nothing being said comes to.
const PLAIN: CharProps = CharProps {
    font: None,
    size: None,
    bold: Some(false),
    italic: Some(false),
    underline: Some(Underline::None),
    strike: Some(Strike::None),
    outline: Some(false),
    shadow: Some(false),
    capitals: Some(Capitals::None),
    hidden: Some(false),
    color: Some(Color::Auto),
    background: Some(Color::Auto),
    position: Some(Position::Normal),
    spacing: Some(Length::ZERO),
    language: None,
};

/// A file has no more places with names.
const MOST_PLACES: usize = 0x3ffb;

/// The mark of a note that has none of its own, where Word can have no note.
const MARK: &str = "*";

impl<'a> Writer<'a> {
    /// Writes blocks, of which the last is a paragraph in the file, where something else may end too.
    pub(super) fn blocks(&mut self, blocks: &[&'a Block], end: End) -> Result<(), Error> {
        self.depth += 1;
        self.budget.depth(self.depth)?;
        let needs_one = !matches!(blocks.last(), Some(Block::Paragraph(_)));
        for (i, block) in blocks.iter().enumerate() {
            match block {
                Block::Paragraph(p) => {
                    let is_last = i + 1 == blocks.len();
                    self.write_paragraph(p, if is_last { end } else { End::Paragraph })?;
                }
                Block::Table(table) => {
                    if matches!(blocks.get(i + 1), Some(Block::Table(_))) {
                        // Word shows them as one if there is nothing between them.
                        self.lose(What::Table, How::Approximated);
                    }
                    self.table(table)?;
                }
            }
        }
        if needs_one {
            if !blocks.is_empty() {
                self.lose(What::ParagraphFormat, How::Approximated);
            }
            self.end_paragraph(None, Said::default(), &Rc::default(), end)?;
        }
        self.depth -= 1;
        Ok(())
    }

    /// Puts the mark at the end of a paragraph, with what is said of it.
    fn end_paragraph(
        &mut self,
        style: Option<StyleId>,
        said: Said,
        mark: &Rc<Said>,
        end: End,
    ) -> Result<(), Error> {
        let mut own = said;
        let is_deep = self.tables > 1;
        if self.tables > 0 {
            own.byte(0x2416, 1);
            own.long(0x6649, self.tables);
            if end == End::Cell && is_deep {
                own.byte(0x244b, 1);
            }
        }
        let unit = match end {
            End::Cell if !is_deep => 7,
            End::Section => 0x0c,
            _ => 0x0d,
        };
        self.put(&[unit], mark)?;
        self.paragraph += 1;
        self.styles.is_none_used |= style.is_none();
        self.end_said(self.styles.number(style), own)
    }

    /// Ends a row of a table.
    pub(super) fn end_row(&mut self, said: Said) -> Result<(), Error> {
        let is_deep = self.tables > 1;
        let mut own = Said::default();
        own.byte(0x2416, 1);
        if is_deep {
            own.byte(0x244b, 1);
            own.byte(0x244c, 1);
        } else {
            own.byte(0x2417, 1);
        }
        own.long(0x6649, self.tables);
        own.0.extend(said.0);
        self.put(&[if is_deep { 0x0d } else { 7 }], &Rc::default())?;
        self.end_said(0, own)
    }

    /// Ends the places that are still open at the end of a text.
    pub(super) fn end_story(&mut self) {
        let at = self.part.text.len().saturating_sub(1) as u32;
        for (_, place) in std::mem::take(&mut self.story.open) {
            self.part.places[place].chars.end = at.max(self.part.places[place].chars.start);
        }
    }

    fn write_paragraph(&mut self, p: &'a Paragraph, end: End) -> Result<(), Error> {
        let document = self.document;
        self.budget.work(1)?;
        let style = self.styles.known(p.style, StyleKind::Paragraph);
        if style != p.style {
            self.lose(What::Style, How::Dropped);
        }
        if p.own.iter().any(|own| own.format != crate::NAME) {
            self.lose(What::Own, How::Dropped);
        }
        let below = self.styles.paras_at(&p.props, style);
        (self.style, self.is_backward) = (style, below.right_to_left == Some(true));

        let numbered = self.story.counts.count(document, &mut self.numbers, p);
        if let Some(label) = p.label.as_ref().filter(|label| label.item.is_some()) {
            let plain = document.default_chars.over(&PLAIN);
            let looks = |inlines: &[Inline]| -> Vec<CharProps> {
                let of = |i: &Inline| self.styles.chars_at(&i.props, i.style, style).over(&plain);
                inlines.iter().map(of).collect()
            };
            match &numbered {
                Some(item) if label.inlines != item.shows => {
                    let (mut was, mut is) = (looks(&label.inlines), looks(&item.shows));
                    was.dedup();
                    is.dedup();
                    if was != is {
                        self.lose(What::List, How::Approximated);
                    }
                }
                Some(_) => {}
                None => self.lose(What::List, How::Replaced),
            }
        }
        // A paragraph is an item by its style alone if the level belongs to that.
        let of_style = self.styles.item(style);
        let is_said = |list: u16, item: docmeleon_text::Item| {
            of_style.is_some_and(|(of, is_linked)| {
                is_linked && (self.numbers.first(of.list), of.level) == (list, item.level)
            })
        };
        let mut said = Said::default();
        let level = match &numbered {
            Some(own) if is_said(own.list, own.item) => None,
            Some(own) => {
                said.byte(0x260a, own.item.level);
                said.word(0x460b, own.list);
                self.numbers.level(own.item)
            }
            None => {
                if of_style.is_some() {
                    said.word(0x460b, 0);
                }
                None
            }
        };
        let is_out = numbered.is_none() && of_style.is_some();
        let (says, tabs) = self.styles.paragraph(&p.props, style, level, is_out);
        paras(&mut said, &says, &tabs, self.is_backward, &mut self.lost);
        let mark = Looks { style: None, says: p.mark.clone() };
        let mark = self.said(&mark, false)?;

        let mut aside = Vec::new();
        if numbered.is_none() {
            self.inlines(p.typed_label(), &mut aside)?;
        }
        self.inlines(&p.inlines, &mut aside)?;
        let own_end = if aside.is_empty() { end } else { End::Paragraph };
        self.end_paragraph(style, said, &mark, own_end)?;
        let count = aside.len();
        for (i, note) in aside.into_iter().enumerate() {
            // Word has no notes here, so that its text comes below.
            self.lose(What::Note, How::Replaced);
            let mark = note.mark.as_deref().unwrap_or(MARK);
            let within = std::mem::replace(&mut self.story.within, Within::Note(Some(mark)));
            let blocks: Vec<_> = note.blocks.iter().collect();
            self.blocks(&blocks, if i + 1 == count { end } else { End::Paragraph })?;
            self.story.within = within;
        }
        Ok(())
    }

    fn inlines(&mut self, inlines: &'a [Inline], aside: &mut Vec<&'a Note>) -> Result<(), Error> {
        self.fields += 1;
        self.budget.depth(self.fields)?;
        for inline in inlines {
            self.budget.work(1)?;
            if let InlineKind::Bookmark(mark) = &inline.kind {
                self.place(mark)?;
                continue;
            }
            let style = self.styles.known(inline.style, StyleKind::Character);
            if style != inline.style {
                self.lose(What::Style, How::Dropped);
            }
            if inline.own.iter().any(|own| own.format != crate::NAME) {
                self.lose(What::Own, How::Dropped);
            }
            let all = &self.document.default_chars;
            let unsaid = self.styles.unsaid(style, self.style, all, &mut self.budget)?;
            let looks = Looks { style, says: inline.props.over(&unsaid) };
            match &inline.kind {
                InlineKind::Text(text) => self.text(text, &looks)?,
                InlineKind::Tab => self.unit(9, &looks)?,
                InlineKind::LineBreak => self.unit(0x0b, &looks)?,
                InlineKind::Break(Break::Page) => self.unit(0x0c, &looks)?,
                InlineKind::Break(Break::Column) => self.unit(0x0e, &looks)?,
                InlineKind::NoteNumber => match self.story.within {
                    Within::Note(Some(mark)) => self.text(mark, &looks)?,
                    Within::Note(None) => self.special(2, &looks, None)?,
                    _ => self.lose(What::Note, How::Dropped),
                },
                InlineKind::Note(id) => self.note(*id, &looks, aside)?,
                InlineKind::Picture(placed) => {
                    if let Some(at) = self.picture(placed)? {
                        self.special(1, &looks, Some(at))?;
                    }
                }
                InlineKind::Field(field) => self.field(field, &looks, aside)?,
                _ => self.lose(What::Unknown, How::Dropped),
            }
        }
        self.fields -= 1;
        Ok(())
    }

    /// What is said of text that looks so. `is_rtl`: it goes from right to left.
    fn said(&mut self, looks: &Looks, is_rtl: bool) -> Result<Rc<Said>, Error> {
        if let Some((known, said)) = &self.last_said
            && known.0 == looks.style
            && known.1 == is_rtl
            && known.2 == looks.says
        {
            return Ok(said.clone());
        }
        let mut said = Said::default();
        if let Some(style) = looks.style {
            // What stands before this would not count.
            said.word(0x4a30, self.styles.number(Some(style)));
        }
        said.0.extend(chars(&looks.says, &mut self.fonts, &mut self.lost).0);
        if is_rtl {
            said.byte(0x085a, 1);
        }
        self.tell();
        self.budget.memory(said.0.len() + 64)?;
        let said = Rc::new(said);
        self.last_said = Some(((looks.style, is_rtl, looks.says.clone()), said.clone()));
        Ok(said)
    }

    /// Puts one character that is no letter.
    fn unit(&mut self, unit: u16, looks: &Looks) -> Result<(), Error> {
        let said = self.said(looks, false)?;
        self.put(&[unit], &said)
    }

    /// Puts one that stands for something else, such as the picture `at` a place in the stream with the data.
    fn special(&mut self, unit: u16, looks: &Looks, at: Option<u32>) -> Result<(), Error> {
        let mut said = self.said(looks, false)?.as_ref().clone();
        if let Some(at) = at {
            said.long(0x6a03, at);
        }
        said.byte(0x0855, 1);
        self.put(&[unit], &Rc::new(said))
    }

    // Text.

    fn text(&mut self, text: &str, looks: &Looks) -> Result<(), Error> {
        self.budget.work(text.len())?;
        let ways = ways(text, self.is_backward);
        let is_rtl = |at: usize| ways.as_ref().is_some_and(|ways| ways.get(at) == Some(&true));
        let of = |(at, (_, c)): (usize, (usize, char))| (is_sign(c), is_rtl(at) && !is_sign(c));
        let mut letters = text.char_indices().enumerate().peekable();
        while let Some(first) = letters.next() {
            let (from, kind) = (first.1.0, of(first));
            while letters.next_if(|next| of(*next) == kind).is_some() {}
            let end = letters.peek().map_or(text.len(), |(_, (at, _))| *at);
            self.piece(&text[from..end], looks, kind)?;
        }
        Ok(())
    }

    /// Writes text that is all of one kind: signs that only their font can show, or letters, which may go from right to left.
    fn piece(&mut self, text: &str, looks: &Looks, (is_signs, is_rtl): (bool, bool)) -> Result<(), Error> {
        let all = || self.styles.chars_at(&looks.says, looks.style, self.style).font;
        let font = looks.says.font.clone().or_else(all).or_else(|| self.document.default_chars.font.clone());
        if is_signs && font.is_none() {
            self.lose(What::Font, How::Approximated);
        }
        // Without a word about it Word takes this one.
        let usual: Arc<str> = if is_signs { "Symbol".into() } else { USUAL_FONT.into() };
        let is_said = font.is_some();
        let font = font.unwrap_or(usual);
        let own = self.fonts.of_letters(text, &font, &mut self.lost);
        let units = self.letters(text);
        let said = if own == font && (is_said || !is_signs) {
            self.said(looks, is_rtl)?
        } else {
            let says = CharProps { font: Some(own), ..looks.says.clone() };
            self.said(&Looks { style: looks.style, says }, is_rtl)?
        };
        self.put(&units, &said)
    }

    /// The characters of text.
    fn letters(&mut self, text: &str) -> Vec<u16> {
        let mut units = Vec::with_capacity(text.len());
        for c in text.chars() {
            match c {
                '\u{2011}' => units.push(0x1e),
                '\u{ad}' => units.push(0x1f),
                '\u{fffe}' | '\u{ffff}' => self.lose(What::Character, How::Dropped),
                c if c.is_control() => self.lose(What::Character, How::Dropped),
                c => units.extend(c.encode_utf16(&mut [0; 2]).iter()),
            }
        }
        units
    }

    // Places with names.

    fn place(&mut self, mark: &Bookmark) -> Result<(), Error> {
        let at = self.part.text.len() as u32;
        match mark {
            Bookmark::Start(name) => {
                self.budget.memory(4 * name.len() + 128)?;
                let own = self.names.get(name);
                if !self.names.used.insert(name.clone()) {
                    self.lose(What::Bookmark, How::Dropped);
                    return Ok(());
                }
                if self.names.used.len() > MOST_PLACES {
                    self.lose(What::Bookmark, How::Dropped);
                    return Ok(());
                }
                if own != **name {
                    self.lose(What::Bookmark, How::Approximated);
                }
                self.story.open.push((name.clone(), self.part.places.len()));
                self.part.places.push(Place { name: own, chars: at..at });
            }
            Bookmark::End(name) => {
                self.budget.work(self.story.open.len())?;
                if let Some(open) = self.story.open.iter().rposition(|(open, _)| open == name) {
                    let (_, place) = self.story.open.remove(open);
                    self.part.places[place].chars.end = at;
                }
            }
        }
        Ok(())
    }

    // Notes.

    fn note(&mut self, id: NoteId, looks: &Looks, aside: &mut Vec<&'a Note>) -> Result<(), Error> {
        let Some(note) = self.document.notes.get(id.0 as usize) else {
            self.lose(What::Note, How::Dropped);
            return Ok(());
        };
        self.used_notes += 1;
        if !matches!(self.story.within, Within::Main) {
            aside.push(note);
            return self.text(note.mark.as_deref().unwrap_or(MARK), looks);
        }
        let which = match note.kind {
            NoteKind::Footnote => 0,
            NoteKind::Endnote => 1,
        };
        let at = self.part.text.len() as u32;
        let mark = note.mark.as_deref();
        match mark {
            Some(mark) => {
                let mark = if mark.is_empty() { MARK } else { mark };
                // The mark ends where the looks do.
                self.part.is_apart = true;
                self.piece(mark, looks, (mark.chars().all(is_sign), false))?;
                self.part.is_apart = true;
            }
            None => self.special(2, looks, None)?,
        }

        // The part of the notes for that of the text, and back.
        let was = (self.style, self.is_backward);
        let around = std::mem::replace(&mut self.part, std::mem::take(&mut self.notes[which].part));
        let within = Within::Note(mark);
        let story = std::mem::replace(&mut self.story, Story { within, ..Story::default() });
        let tables = std::mem::take(&mut self.tables);
        let start = self.part.text.len() as u32;
        let blocks: Vec<_> = note.blocks.iter().collect();
        self.blocks(&blocks, End::Paragraph)?;
        self.end_story();
        (self.story, self.tables) = (story, tables);
        let notes = &mut self.notes[which];
        notes.part = std::mem::replace(&mut self.part, around);
        notes.starts.push(start);
        notes.places.push((at, mark.is_none()));
        (self.style, self.is_backward) = was;
        self.budget.memory(16)
    }

    // Fields.

    fn field(&mut self, field: &'a Field, looks: &Looks, aside: &mut Vec<&'a Note>) -> Result<(), Error> {
        let instruction = match &field.kind {
            // What it is stands with the pictures, and is not kept.
            FieldKind::Word(own) if has_more(own, &field.result) => {
                self.lose(What::Field, How::Approximated);
                return self.inlines(&field.result, aside);
            }
            FieldKind::Link(to) if field.result.is_empty() || matches!(&to[..], "" | "#") => {
                self.lose(What::Field, How::Dropped);
                return self.inlines(&field.result, aside);
            }
            FieldKind::Link(to) => match to.strip_prefix('#') {
                Some(name) => FieldKind::Link(format!("#{}", self.names.get(name))).to_word(),
                None => field.kind.to_word(),
            },
            kind => kind.to_word(),
        };
        self.budget.memory(3 * instruction.len())?;
        self.field_mark(0x13, number_of_field(&instruction).unwrap_or(1), looks)?;
        let units = self.letters(&format!(" {instruction} "));
        let said = self.said(looks, false)?;
        self.put(&units, &said)?;
        self.field_mark(0x14, 0xff, looks)?;
        self.inlines(&field.result, aside)?;
        // It has a result, and may be in another one.
        self.field_mark(0x15, if self.fields > 1 { 0xc0 } else { 0x80 }, looks)
    }

    fn field_mark(&mut self, unit: u16, says: u8, looks: &Looks) -> Result<(), Error> {
        self.budget.memory(8)?;
        self.part.fields.push((self.part.text.len() as u32, [unit as u8, says]));
        self.special(unit, looks, None)
    }
}

/// Whether a field has more than its instruction: one of a form, or an object that shows a picture. LibreOffice shows nothing of
/// these if the rest is not there.
fn has_more(instruction: &str, result: &[Inline]) -> bool {
    let word = instruction.split_whitespace().next().unwrap_or_default();
    let is_one = |of: &[&str]| of.iter().any(|own| own.eq_ignore_ascii_case(word));
    is_one(&["FORMTEXT", "FORMCHECKBOX", "FORMDROPDOWN"])
        || is_one(&["EMBED", "LINK"])
            && result.iter().any(|inline| matches!(inline.kind, InlineKind::Picture(_)))
}

/// Whether a block shows anything.
pub(super) fn shows(block: &Block) -> bool {
    match block {
        Block::Paragraph(p) => !p.is_empty(),
        Block::Table(_) => true,
    }
}

/// Which characters of a text go from right to left; none if all go as usual. Signs and spaces go with the letters at both sides,
/// or as the paragraph does.
fn ways(text: &str, is_backward: bool) -> Option<Vec<bool>> {
    let way = |c: char| match c {
        '\u{590}'..='\u{8ff}'
        | '\u{fb1d}'..='\u{fdff}'
        | '\u{fe70}'..='\u{fefc}'
        | '\u{10800}'..='\u{10fff}'
        | '\u{1e800}'..='\u{1efff}' => Some(true),
        c if c.is_alphabetic() => Some(false),
        _ => None,
    };
    if !is_backward && !text.chars().any(|c| way(c) == Some(true)) {
        return None;
    }
    let mut ways: Vec<bool> = Vec::new();
    let mut last = None;
    let mut open = 0;
    for c in text.chars() {
        match way(c) {
            Some(own) => {
                let between = if last == Some(own) { own } else { is_backward };
                ways.extend(std::iter::repeat_n(between, open));
                ways.push(own);
                (last, open) = (Some(own), 0);
            }
            None => open += 1,
        }
    }
    ways.extend(std::iter::repeat_n(is_backward, open));
    Some(ways)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_of_places() {
        let mut names = Names::default();
        assert_eq!(names.get("one"), "one");
        assert_eq!(names.get("One"), "One_2");
        assert_eq!(names.get("a b"), "a_b");
        assert_eq!(names.get("a\"b"), "a_b_2");
        assert_eq!(names.get("a-b"), "a-b");
        assert_eq!(names.get("a b"), "a_b");
        assert_eq!(names.get("1"), "1");
        assert_eq!(names.get(""), "_");
        assert_eq!(names.get(&"x".repeat(50)).len(), 40);
    }

    #[test]
    fn from_right_to_left() {
        let show = |text, is_backward| {
            let ways = ways(text, is_backward);
            ways.map(|ways| ways.into_iter().map(|way| if way { '<' } else { '>' }).collect::<String>())
        };
        assert_eq!(show("abc 1", false), None);
        assert_eq!(show("a אב ג.", false).unwrap(), ">><<<<>");
        assert_eq!(show("a אב ג.", true).unwrap(), "><<<<<<");
        assert_eq!(show("1.", true).unwrap(), "<<");
    }
}
