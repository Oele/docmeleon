//! The text: paragraphs, and what is in them.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use docmeleon_core::{Color, Error, How, Length, What};
use docmeleon_packing::xml::escape;
use docmeleon_text::{
    Block, Bookmark, Break, Capitals, CharProps, Field, FieldKind, Inline, InlineKind, Note, NoteId,
    NoteKind, Paragraph, Position, Strike, StyleId, StyleKind, Underline,
};

use super::properties::{Said, attribute, chars, paras, put};
use super::{Part, RELATIONS, Story, USUAL_FONT, Writer, is_sign};

/// What a text is.
#[derive(Clone, Copy, Debug, Default)]
pub(super) enum Within<'a> {
    /// The main one.
    #[default]
    Main,
    /// A header or a footer.
    Band,
    /// A note, with the mark that it has in the place of a number.
    Note(NoteKind, Option<&'a str>),
}

/// The names of places in the file, which have no more than forty letters.
#[derive(Debug, Default)]
pub(super) struct Names {
    known: HashMap<Arc<str>, String>,
    /// In small letters, as capitals make no difference.
    taken: HashSet<String>,
    /// Those of places that are in the file.
    used: HashSet<Arc<str>>,
    count: usize,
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

/// The mark of a note that has none of its own, where Word can have no note.
const MARK: &str = "*";

impl<'a> Writer<'a> {
    /// Writes blocks, of which the last is a paragraph in the file, and says there that a section `ends`.
    pub(super) fn blocks(&mut self, blocks: &[&'a Block], ends: Option<&str>) -> Result<(), Error> {
        self.depth += 1;
        self.budget.depth(self.depth)?;
        let needs_one = !matches!(blocks.last(), Some(Block::Paragraph(_)));
        for (i, block) in blocks.iter().enumerate() {
            match block {
                Block::Paragraph(p) => {
                    self.write_paragraph(p, ends.filter(|_| i + 1 == blocks.len()))?;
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
            self.has_no_style();
            let style = self.styles.id_of_paragraph(None).map(|id| format!("<w:pStyle w:val=\"{id}\"/>"));
            let props = style.unwrap_or_default() + ends.unwrap_or_default();
            let out = &mut self.part.text;
            if props.is_empty() {
                out.push_str("<w:p/>");
            } else {
                put!(out, "<w:p><w:pPr>{props}</w:pPr></w:p>");
            }
            self.paragraph += 1;
        }
        self.depth -= 1;
        self.pay()
    }

    fn has_no_style(&mut self) {
        (self.style, self.is_backward) = (None, false);
    }

    /// Ends the places that are still open at the end of a text.
    pub(super) fn end_story(&mut self) {
        for (_, id) in std::mem::take(&mut self.story.open) {
            put!(self.part.text, "<w:bookmarkEnd w:id=\"{id}\"/>");
        }
    }

    fn write_paragraph(&mut self, p: &'a Paragraph, ends: Option<&str>) -> Result<(), Error> {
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

        let language = document.default_chars.language.as_deref();
        let numbered = self.story.counts.count(document, &mut self.numbers, p, language);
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
        let is_said = |list: usize, item: docmeleon_text::Item| {
            of_style.is_some_and(|(of, is_linked)| {
                is_linked && (self.numbers.first(of.list), of.level) == (list, item.level)
            })
        };
        let (item, level) = match &numbered {
            Some(own) if is_said(own.list, own.item) => (None, None),
            Some(own) => (Some((own.list, usize::from(own.item.level))), self.numbers.level(own.item)),
            None => (of_style.map(|_| (0, 0)), None),
        };
        let is_out = numbered.is_none() && of_style.is_some();
        let (says, tabs) = self.styles.paragraph(&p.props, style, level, is_out);

        let mut props = String::new();
        let id = self.styles.id_of_paragraph(style).map(str::to_owned);
        paras(&mut props, Said { style: id.as_deref(), item, tabs: &tabs }, &says, &mut self.lost);
        let mut mark = String::new();
        chars(&mut mark, None, &p.mark, false, &mut self.lost);
        if !mark.is_empty() {
            put!(props, "<w:rPr>{mark}</w:rPr>");
        }
        props.push_str(ends.unwrap_or_default());
        self.tell();
        self.part.text.push_str("<w:p>");
        if !props.is_empty() {
            put!(self.part.text, "<w:pPr>{props}</w:pPr>");
        }
        let mut aside = Vec::new();
        if numbered.is_none() {
            self.inlines(p.typed_label(), &mut aside)?;
        }
        self.inlines(&p.inlines, &mut aside)?;
        self.part.text.push_str("</w:p>");
        self.pay()?;
        self.paragraph += 1;
        for note in aside {
            // Word has no notes here, so that its text comes below.
            self.lose(What::Note, How::Replaced);
            let mark = note.mark.as_deref().unwrap_or(MARK);
            let within = std::mem::replace(&mut self.story.within, Within::Note(note.kind, Some(mark)));
            let blocks: Vec<_> = note.blocks.iter().collect();
            self.blocks(&blocks, None)?;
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
                InlineKind::Tab => self.run(&looks, false, "<w:tab/>"),
                InlineKind::LineBreak => self.run(&looks, false, "<w:br/>"),
                InlineKind::Break(Break::Page) => self.run(&looks, false, "<w:br w:type=\"page\"/>"),
                InlineKind::Break(Break::Column) => self.run(&looks, false, "<w:br w:type=\"column\"/>"),
                InlineKind::NoteNumber => match self.story.within {
                    Within::Note(_, Some(mark)) => self.text(mark, &looks)?,
                    Within::Note(NoteKind::Endnote, None) => self.run(&looks, false, "<w:endnoteRef/>"),
                    _ => self.run(&looks, false, "<w:footnoteRef/>"),
                },
                InlineKind::Note(id) => self.note(*id, &looks, aside)?,
                InlineKind::Picture(placed) => {
                    if let Some(drawing) = self.picture(placed)? {
                        self.run(&looks, false, &drawing);
                    }
                }
                InlineKind::Field(field) => self.field(field, &looks, aside)?,
                _ => self.lose(What::Unknown, How::Dropped),
            }
        }
        self.fields -= 1;
        Ok(())
    }

    /// Writes a run with this in it.
    fn run(&mut self, looks: &Looks, is_rtl: bool, content: &str) {
        self.part.text.push_str("<w:r>");
        let mut props = String::new();
        let style = looks.style.map(|style| self.styles.id(style).to_owned());
        chars(&mut props, style.as_deref(), &looks.says, is_rtl, &mut self.lost);
        self.tell();
        if !props.is_empty() {
            put!(self.part.text, "<w:rPr>{props}</w:rPr>");
        }
        put!(self.part.text, "{content}</w:r>");
    }

    // Text.

    fn text(&mut self, text: &str, looks: &Looks) -> Result<(), Error> {
        self.budget.work(text.len())?;
        // A character takes up to some thirty bytes, but nearly all take one.
        self.budget.memory(text.len())?;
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
        self.pay()
    }

    /// Writes text that is all of one kind: signs that only their font can show, or letters, which may go from right to left.
    fn piece(&mut self, text: &str, looks: &Looks, (is_signs, is_rtl): (bool, bool)) -> Result<(), Error> {
        let all = || self.styles.chars_at(&looks.says, looks.style, self.style).font;
        let font = looks.says.font.clone().or_else(all).or_else(|| self.document.default_chars.font.clone());
        let mut content = String::new();
        if is_signs {
            if font.is_none() {
                self.lose(What::Font, How::Approximated);
            }
            let font = font.unwrap_or_else(|| "Symbol".into());
            for c in text.chars() {
                content.push_str("<w:sym");
                attribute(&mut content, "w:font", &font);
                put!(content, " w:char=\"{:04X}\"/>", u32::from(c));
            }
            self.fonts.signs.insert(font);
            self.run(looks, false, &content);
            return Ok(());
        }
        self.letters(text, &mut content);
        // Without a word about it Word takes this one.
        let font = font.unwrap_or_else(|| USUAL_FONT.into());
        let own = self.fonts.of_letters(text, &font, &mut self.lost);
        if own == font {
            self.run(looks, is_rtl, &content);
        } else {
            let says = CharProps { font: Some(own), ..looks.says.clone() };
            self.run(&Looks { style: looks.style, says }, is_rtl, &content);
        }
        Ok(())
    }

    /// The elements for text.
    fn letters(&mut self, text: &str, out: &mut String) {
        let mut piece = String::new();
        let put = |piece: &mut String, out: &mut String| {
            if !piece.is_empty() {
                let has_space = |c: Option<char>| c.is_some_and(char::is_whitespace);
                let is_kept = has_space(piece.chars().next()) || has_space(piece.chars().last());
                out.push_str(if is_kept { "<w:t xml:space=\"preserve\">" } else { "<w:t>" });
                escape(piece, out);
                out.push_str("</w:t>");
                piece.clear();
            }
        };
        for c in text.chars() {
            match c {
                '\u{2011}' | '\u{ad}' => {
                    put(&mut piece, out);
                    out.push_str(if c == '\u{ad}' { "<w:softHyphen/>" } else { "<w:noBreakHyphen/>" });
                }
                '\u{fffe}' | '\u{ffff}' => self.lose(What::Character, How::Dropped),
                c if c.is_control() => self.lose(What::Character, How::Dropped),
                c => piece.push(c),
            }
        }
        put(&mut piece, out);
    }

    // Places with names.

    fn place(&mut self, mark: &Bookmark) -> Result<(), Error> {
        match mark {
            Bookmark::Start(name) => {
                self.budget.memory(4 * name.len() + 128)?;
                let own = self.names.get(name);
                if !self.names.used.insert(name.clone()) {
                    self.lose(What::Bookmark, How::Dropped);
                    return Ok(());
                }
                if own != **name {
                    self.lose(What::Bookmark, How::Approximated);
                }
                let id = self.names.count;
                self.names.count += 1;
                self.story.open.push((name.clone(), id));
                put!(self.part.text, "<w:bookmarkStart w:id=\"{id}\" w:name=\"{own}\"/>");
            }
            Bookmark::End(name) => {
                self.budget.work(self.story.open.len())?;
                if let Some(at) = self.story.open.iter().rposition(|(open, _)| open == name) {
                    let (_, id) = self.story.open.remove(at);
                    put!(self.part.text, "<w:bookmarkEnd w:id=\"{id}\"/>");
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
        let (which, name) = match note.kind {
            NoteKind::Footnote => (0, "footnote"),
            NoteKind::Endnote => (1, "endnote"),
        };
        self.notes[which].1 += 1;
        let id = self.notes[which].1;
        let mark = note.mark.as_deref();
        let mut reference = format!("<w:{name}Reference");
        if mark.is_some() {
            reference.push_str(" w:customMarkFollows=\"1\"");
        }
        put!(reference, " w:id=\"{id}\"/>");
        if let Some(mark) = mark {
            self.letters(mark, &mut reference);
        }
        self.run(looks, false, &reference);

        // The part of the notes for that of the text, and back.
        let was = (self.style, self.is_backward);
        let mut part = std::mem::take(&mut self.notes[which].0);
        if part.text.is_empty() {
            part = Part::new(&format!("{name}s"));
            for (id, kind) in [(-1, "separator"), (0, "continuationSeparator")] {
                put!(
                    part.text,
                    "<w:{name} w:type=\"{kind}\" w:id=\"{id}\"><w:p><w:r><w:{kind}/></w:r></w:p></w:{name}>"
                );
            }
        }
        std::mem::swap(&mut self.part, &mut part);
        let within = Within::Note(note.kind, mark);
        let story = std::mem::replace(&mut self.story, Story { within, ..Story::default() });
        put!(self.part.text, "<w:{name} w:id=\"{id}\">");
        let blocks: Vec<_> = note.blocks.iter().collect();
        self.blocks(&blocks, None)?;
        self.end_story();
        put!(self.part.text, "</w:{name}>");
        self.story = story;
        std::mem::swap(&mut self.part, &mut part);
        self.notes[which].0 = part;
        (self.style, self.is_backward) = was;
        Ok(())
    }

    // Fields.

    fn field(&mut self, field: &'a Field, looks: &Looks, aside: &mut Vec<&'a Note>) -> Result<(), Error> {
        if let FieldKind::Link(to) = &field.kind {
            if field.result.is_empty() || matches!(&to[..], "" | "#") {
                self.lose(What::Field, How::Dropped);
                return self.inlines(&field.result, aside);
            }
            self.budget.memory(3 * to.len())?;
            let mut link = String::from("<w:hyperlink");
            match to.strip_prefix('#') {
                Some(name) => attribute(&mut link, "w:anchor", &self.names.get(name)),
                None => {
                    let kind = format!("{RELATIONS}hyperlink");
                    let id = self.part.relations.add(&kind, &address(to), true);
                    attribute(&mut link, "r:id", &id);
                }
            }
            put!(self.part.text, "{link} w:history=\"1\">");
            self.inlines(&field.result, aside)?;
            self.part.text.push_str("</w:hyperlink>");
            return Ok(());
        }
        let mut instruction = String::from("<w:instrText xml:space=\"preserve\"> ");
        escape(&field.kind.to_word(), &mut instruction);
        instruction.push_str(" </w:instrText>");
        self.run(looks, false, "<w:fldChar w:fldCharType=\"begin\"/>");
        self.run(looks, false, &instruction);
        self.run(looks, false, "<w:fldChar w:fldCharType=\"separate\"/>");
        self.inlines(&field.result, aside)?;
        self.run(looks, false, "<w:fldChar w:fldCharType=\"end\"/>");
        Ok(())
    }
}

/// An address without what no address may have.
fn address(to: &str) -> String {
    let mut out = String::with_capacity(to.len());
    for c in to.chars() {
        match c {
            ' ' | '"' | '<' | '>' => put!(out, "%{:02X}", u32::from(c)),
            c if c.is_control() => {}
            c => out.push(c),
        }
    }
    out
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

    #[test]
    fn addresses() {
        assert_eq!(address("https://example.org/a b?q={x}&é"), "https://example.org/a%20b?q={x}&é");
    }
}
