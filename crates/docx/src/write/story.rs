//! The text: paragraphs, and what is in them.

use docmeleon_core::{Error, How, What};
use docmeleon_packing::xml::escape;
use docmeleon_text::{
    Block, Bookmark, Break, CharProps, Field, FieldKind, Inline, InlineKind, Note, NoteId, NoteKind,
    Paragraph, StyleId, StyleKind,
};
use docmeleon_word::write::text::{MARK, PLAIN, USUAL_FONT, pieces};

use super::properties::{Said, attribute, chars, font_name, paras, put};
use super::{Part, RELATIONS, Story, Writer};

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

/// How text looks, with its style.
struct Looks {
    style: Option<StyleId>,
    /// What it says in the file.
    says: CharProps,
}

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
                Block::Table(_) if i > 0 && matches!(blocks[i - 1], Block::Table(_)) => {
                    // Word shows them as one if there is nothing between them.
                    self.lose(What::Table, How::Approximated);
                }
                Block::Table(_) => {
                    let tables = blocks[i..].iter().map_while(|block| match block {
                        Block::Table(table) => Some(table),
                        Block::Paragraph(_) => None,
                    });
                    self.table(&tables.collect::<Vec<_>>())?;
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
        let below = self.styles.standing.paras_at(&p.props, style);
        (self.style, self.is_backward) = (style, below.right_to_left == Some(true));

        let language = document.default_chars.language.as_deref();
        let numbered = self.story.counts.count(document, &mut self.numbers, p, language);
        if let Some(label) = p.label.as_ref().filter(|label| label.item.is_some()) {
            let plain = document.default_chars.over(&PLAIN);
            match &numbered {
                Some(own) if label.inlines != own.shows => {
                    let labels = [&label.inlines[..], &own.shows];
                    if !self.styles.standing.look_the_same(labels, style, &plain) {
                        self.lose(What::List, How::Approximated);
                    }
                }
                Some(_) => {}
                None => self.lose(What::List, How::Replaced),
            }
        }
        let of_style = self.styles.standing.item(style);
        let (item, level) = match &numbered {
            Some(own) if self.numbers.is_by_style(own, of_style) => (None, None),
            Some(own) => (Some((own.list, usize::from(own.item.level))), self.numbers.level(own.item)),
            None => (of_style.map(|_| (0, 0)), None),
        };
        let is_out = numbered.is_none() && of_style.is_some();
        let (says, tabs) = self.styles.standing.paragraph(&p.props, style, level, is_out);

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
            let by_styles = CharProps::default();
            let unsaid = self.styles.standing.unsaid(style, self.style, &by_styles, all, &mut self.budget)?;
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
        for (piece, kind) in pieces(text, self.is_backward) {
            self.piece(piece, looks, kind)?;
        }
        self.pay()
    }

    /// Writes text that is all of one kind: signs that only their font can show, or letters, which may go from right to left.
    fn piece(&mut self, text: &str, looks: &Looks, (is_signs, is_rtl): (bool, bool)) -> Result<(), Error> {
        let all = || self.styles.standing.chars_at(&looks.says, looks.style, self.style).font;
        let font = looks.says.font.clone().or_else(all).or_else(|| self.document.default_chars.font.clone());
        let mut content = String::new();
        if is_signs {
            if font.is_none() {
                self.lose(What::Font, How::Approximated);
            }
            let font = font.unwrap_or_else(|| "Symbol".into());
            let own = font_name(&font);
            for c in text.chars() {
                content.push_str("<w:sym");
                attribute(&mut content, "w:font", &own);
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
                let Some(id) = self.names.place(name) else {
                    self.lose(What::Bookmark, How::Dropped);
                    return Ok(());
                };
                if own != **name {
                    self.lose(What::Bookmark, How::Approximated);
                }
                self.story.open.push((name.clone(), id));
                put!(self.part.text, "<w:bookmarkStart w:id=\"{id}\"");
                attribute(&mut self.part.text, "w:name", &own);
                self.part.text.push_str("/>");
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
        // Word takes no higher number, but goes far down.
        let id = self.notes[which].1 as i64;
        let id = if id <= 0x7fff { id } else { 0x7ffe - id };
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn addresses() {
        assert_eq!(address("https://example.org/a b?q={x}&é"), "https://example.org/a%20b?q={x}&é");
    }
}
