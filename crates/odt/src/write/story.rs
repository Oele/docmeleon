//! Text: paragraphs and what is in them.

use std::collections::HashMap;

use docmeleon_core::{Error, How, Length, What};
use docmeleon_text::{
    Block, Bookmark, Break, CharProps, Counter, Field, FieldKind, Inline, InlineKind, Item, ListId, NoteId,
    NoteKind, ParaProps, Paragraph, Picture, PlacedPicture, Sides, StyleId, StyleKind,
};

use super::pages::Turn;
use super::props::{Raise, chars, is_kerned, kerning, paras, plain};
use super::sheet::{Kind, is_letter, style_for};
use super::tags::Tags;
use super::{NumberLook, Writer, raise_at};
use crate::field::{self, Known};
use crate::file::Part;
use crate::picture;
use crate::read::{USUAL, number_name};
use crate::units::length_text;

/// A stretch of text in which lists are counted by themselves.
#[derive(Default)]
pub(super) struct Flow {
    /// A page can end in it.
    pub(super) has_pages: bool,
    /// It is a note, a header or a footer.
    is_aside: bool,
    pub(super) counter: Counter,
    /// The list that is open, and how many levels of it are.
    pub(super) open: Option<(ListId, usize)>,
    /// The names of the elements where each list was last.
    pub(super) last: HashMap<ListId, String>,
    /// What the next paragraph or table says of its page.
    pub(super) turn: Option<Turn>,
    /// The number of a note belongs here, by itself.
    needs_number: bool,
    /// The number stands there already, before a paragraph that does not say so. A later one does, and needs none any more.
    has_early_number: bool,
    /// What the number of this note is.
    number: String,
    is_endnote: bool,
}

impl Flow {
    /// The text itself.
    pub(super) fn on_pages() -> Flow {
        Flow { has_pages: true, ..Flow::default() }
    }

    /// A header or a footer.
    pub(super) fn aside() -> Flow {
        Flow { is_aside: true, ..Flow::default() }
    }
}

/// What letters look like where they stand, as far as it needs no word.
struct Around {
    /// The style of the paragraph.
    paragraph: Option<StyleId>,
    /// The mark at the end of the paragraph, whose look all letters in it have.
    look: CharProps,
    raise: Raise,
}

/// Where the text of a paragraph has come.
struct Line {
    /// A space here would count for nothing: it is the first one, or there was one before it.
    is_after_space: bool,
    /// Where the last thing is, if that is one space.
    space: Option<usize>,
    /// It is in a link, which cannot have another one in it.
    is_in_link: bool,
    /// Something that shows is in it.
    has_more: bool,
}

impl Writer<'_> {
    /// Writes blocks, or an empty paragraph if there are none.
    pub(super) fn blocks(&mut self, blocks: &[Block], out: &mut Tags, flow: &mut Flow) -> Result<(), Error> {
        self.enter()?;
        for block in blocks {
            match block {
                Block::Paragraph(p) => self.paragraph(p, out, flow)?,
                Block::Table(table) => {
                    self.go_to_item(None, out, flow);
                    self.table(table, out, flow)?;
                }
            }
            self.pay(out)?;
        }
        if blocks.is_empty() {
            self.paragraph(&Paragraph::default(), out, flow)?;
        }
        self.go_to_item(None, out, flow);
        self.leave();
        Ok(())
    }

    /// A paragraph, or some of them if pages end in it.
    fn paragraph(&mut self, p: &Paragraph, out: &mut Tags, flow: &mut Flow) -> Result<(), Error> {
        self.budget.work(1)?;
        if !p.own.is_empty() && p.own.iter().any(|own| own.format != "odt") {
            self.lose(What::Own, How::Dropped);
        }
        let style =
            p.style.filter(|&id| self.document.style(id).is_some_and(|s| s.kind == StyleKind::Paragraph));
        if style != p.style {
            self.lose(What::Style, How::Dropped);
        }
        if style.is_none() && self.has_usual {
            // Programs give it that one, whatever the file says.
            self.lose(What::Style, How::Approximated);
        }
        let item =
            p.label.as_ref().and_then(|label| label.item).filter(|item| self.list_name(*item).is_some());
        let typed = if item.is_none() { p.typed_label() } else { &[] };

        let has_pages = flow.has_pages;
        let break_at = |inline: &Inline| match inline.kind {
            InlineKind::Break(to) if has_pages => Some(to),
            _ => None,
        };
        let mut pieces = p.inlines.split(|inline| break_at(inline).is_some());
        let mut breaks = p.inlines.iter().filter_map(break_at);
        let mut piece = pieces.next().unwrap_or_default();
        let mut props = p.props.clone();
        let mut before = None;
        let mut marks: &[Inline] = &[];
        // One that starts with a new page is a paragraph that starts one, if it does not do that already.
        let shows_nothing = !piece.iter().any(has_look);
        let is_free = p.label.is_none() && flow.turn.is_none() && !flow.needs_number;
        if shows_nothing && is_free && self.paras_at(&props, style).page_break_before != Some(true) {
            before = breaks.next();
            if before.is_some() {
                marks = piece;
                piece = pieces.next().unwrap_or_default();
            }
        }
        self.go_to_item(item, out, flow);
        if let Some(item) = item {
            self.tell_label(p, item, flow);
        }
        let mark = &p.mark;
        self.piece(
            &Piece { style, props: &props, mark, item, before, inlines: [typed, marks, piece] },
            out,
            flow,
        )?;
        for (piece, before) in pieces.zip(breaks) {
            // What comes after the break goes on where the paragraph was: it has nothing before it.
            self.lose(What::ParagraphFormat, How::Approximated);
            self.go_to_item(None, out, flow);
            (props.first_line, props.above) = (Some(Length::ZERO), Some(Length::ZERO));
            props.page_break_before = None;
            let inlines = [&[][..], &[], piece];
            self.piece(
                &Piece { style, props: &props, mark, item: None, before: Some(before), inlines },
                out,
                flow,
            )?;
        }
        self.paragraph += 1;
        Ok(())
    }

    /// The file says only what the list shows before an item. What the document has there may be another number.
    fn tell_label(&mut self, p: &Paragraph, item: Item, flow: &Flow) {
        let language = self.document.default_chars.language.as_deref();
        let list = &self.document.lists[item.list.0 as usize];
        let [own, shown] = [p.typed_label(), &flow.counter.show(list, item, &p.mark, language)].map(|all| {
            let mut text = String::new();
            all.iter().for_each(|inline| text_of(inline, &mut text, 0));
            text
        });
        if own != shown {
            self.lose(What::List, How::Approximated);
        }
    }

    fn piece(&mut self, piece: &Piece, out: &mut Tags, flow: &mut Flow) -> Result<(), Error> {
        let Piece { style, props, item, before, .. } = *piece;
        let (at, below) = (self.paras_at(props, style), self.paras_at(&ParaProps::default(), style));
        let mut said = self.said(props, &at, &below);
        match before {
            Some(Break::Page) => said.paras.page_break_before = Some(true),
            Some(Break::Column) => said.is_in_new_column = true,
            None => {}
        }
        let list_of_style = self.list_of_style(style);
        if item.is_some() {
            // Its list has a word to say too, but not more than it has itself.
            said.left = Some(super::props::margins(&at).0);
            said.paras.first_line = at.first_line;
        }
        let around = self.around(piece);

        let mut name = self.name_of(style, StyleKind::Paragraph).map(str::to_owned);
        if name.is_none() && flow.is_aside && at.outline_level.unwrap_or(0) == 0 {
            // LibreOffice would give it a style of its own for notes, headers or footers, with other tab stops, indents and sizes.
            name = Some(USUAL.to_owned());
            self.needs_usual = true;
        }
        let mut own = style_for("paragraph");
        let empty = own.len();
        if let Some(turn) = flow.turn.take() {
            if let Some(master) = &turn.master {
                own.say("style:master-page-name", master);
            }
            said.page_number = turn.number;
        }
        match (item, list_of_style) {
            (None, Some(_)) => {
                own.say("style:list-style-name", "");
            }
            (Some(item), Some(other)) if item.list != other.list => {
                let list = self.list_name(item).unwrap_or_default().to_owned();
                own.say("style:list-style-name", &list);
            }
            _ => {}
        }
        paras(&mut own, &said);
        let below = self.chars_at(&CharProps::default(), None, style);
        let mut look = around.look.beyond(&below, &plain());
        let raise_below = raise_at(&below);
        look.position = (around.raise != raise_below).then(|| around.look.position.unwrap_or_default());
        let is_closer = is_kerned(&around.look);
        look.kerning = kerning(is_closer).filter(|_| is_closer != is_kerned(&below));
        self.tell_fonts(&look);
        chars(&mut own, &look, around.raise, props.hyphenation);
        let level = at.outline_level.unwrap_or(0).min(10);
        // A heading without a style would get that of its level: one of the document, or one that the program has by itself.
        let is_bare = name.is_none() && level > 0;
        let own = if own.len() > empty || is_bare {
            if let Some(name) = &name {
                own.say_first("style:parent-style-name", name);
            }
            Some(self.auto(Kind::Paragraph, own)?)
        } else {
            None
        };

        out.start(if level > 0 { "text:h" } else { "text:p" });
        if let Some(name) = own.as_deref().or(name.as_deref()) {
            out.say("text:style-name", name);
        }
        if level > 0 {
            out.say("text:outline-level", &level.to_string());
        }
        let mut line = Line { is_after_space: true, space: None, is_in_link: false, has_more: false };
        for inlines in piece.inlines {
            self.inlines(inlines, &around, out, &mut line, flow)?;
        }
        if std::mem::replace(&mut flow.needs_number, false) {
            // It has one, whether the document says so or not.
            flow.has_early_number = true;
            self.lose(What::Note, How::Approximated);
        }
        if let Some(at) = line.space {
            // Not all programs take a space at the end for one.
            out.replace(at, " ", "<text:s/>");
        }
        out.end().line();
        Ok(())
    }

    /// The look of all letters of a paragraph: that of the mark at its end, as far as they can all have it.
    fn around(&mut self, piece: &Piece) -> Around {
        let mut mark = piece.mark.clone();
        let below = self.chars_at(&CharProps::default(), None, piece.style);
        // What nothing below says cannot be taken back.
        let (font, language) = (
            below.font.is_none() && mark.font.is_some(),
            below.language.is_none() && mark.language.is_some(),
        );
        if font || language {
            let mut has_other = [false; 2];
            for inlines in piece.inlines {
                self.has_unsaid(inlines, &mut has_other);
            }
            if font && has_other[0] {
                mark.font = None;
            }
            if language && has_other[1] {
                mark.language = None;
            }
            if mark != *piece.mark {
                self.lose(What::CharacterFormat, How::Approximated);
            }
        }
        let look = mark.over(&below);
        Around { paragraph: piece.style, raise: raise_at(&look), look }
    }

    /// Whether there are letters without a word of their font, or of their language.
    fn has_unsaid(&self, inlines: &[Inline], has: &mut [bool; 2]) {
        for inline in inlines {
            if let InlineKind::Field(field) = &inline.kind
                && !field.result.is_empty()
            {
                self.has_unsaid(&field.result, has);
            } else if has_look(inline) && !matches!(inline.kind, InlineKind::NoteNumber) {
                let of_style = self.chars_of(inline.style);
                has[0] |= inline.props.font.is_none() && of_style.is_none_or(|style| style.font.is_none());
                has[1] |=
                    inline.props.language.is_none() && of_style.is_none_or(|style| style.language.is_none());
            }
        }
    }

    fn inlines(
        &mut self,
        inlines: &[Inline],
        around: &Around,
        out: &mut Tags,
        line: &mut Line,
        flow: &mut Flow,
    ) -> Result<(), Error> {
        self.enter()?;
        // The looks that the elements that are open give, and how many of these there are.
        let mut open: Option<(&Inline, usize)> = None;
        for inline in inlines {
            self.budget.work(1)?;
            if inline.own.iter().any(|own| own.format != "odt") {
                self.lose(What::Own, How::Dropped);
            }
            let is_same =
                open.is_some_and(|(last, _)| (last.style, &last.props) == (inline.style, &inline.props));
            let has_no_look = match &inline.kind {
                InlineKind::Bookmark(_) => true,
                // A link looks as its text does.
                InlineKind::Field(Field { kind: FieldKind::Link(_), result }) => {
                    let has_text = result.iter().any(has_look);
                    if has_text {
                        self.close(&mut open, out);
                    }
                    has_text
                }
                InlineKind::NoteNumber if flow.needs_number || flow.has_early_number => true,
                _ => false,
            };
            if !has_no_look && !is_same {
                self.close(&mut open, out);
                // A field shows its text, and looks as that does.
                let of = match &inline.kind {
                    InlineKind::Field(field) => {
                        field.result.iter().find(|one| has_look(one)).unwrap_or(inline)
                    }
                    _ => inline,
                };
                let count = self.start_look(of, around, out)?;
                open = Some((of, count));
            }
            self.inline(inline, around, out, line, flow)?;
            if open.is_some_and(|(of, _)| !std::ptr::eq(of, inline)) && !has_no_look && !is_same {
                self.close(&mut open, out);
            }
        }
        self.close(&mut open, out);
        self.leave();
        Ok(())
    }

    fn close(&mut self, open: &mut Option<(&Inline, usize)>, out: &mut Tags) {
        for _ in 0..open.take().map_or(0, |(_, count)| count) {
            out.end();
        }
    }

    /// Starts the elements that give letters their look, and tells how many these are.
    fn start_look(&mut self, inline: &Inline, around: &Around, out: &mut Tags) -> Result<usize, Error> {
        let style = inline
            .style
            .filter(|&id| self.document.style(id).is_some_and(|s| s.kind == StyleKind::Character));
        if style != inline.style {
            self.lose(What::Style, How::Dropped);
        }
        let mut count = 0;
        if let Some(name) = self.name_of(style, StyleKind::Character) {
            out.start("text:span").say("text:style-name", name);
            count += 1;
        }
        let look = self.chars_at(&inline.props, style, around.paragraph);
        let below =
            self.chars_of(style).map_or_else(|| around.look.clone(), |style| style.over(&around.look));
        let mut own = look.beyond(&below, &plain());
        let (raise, raise_below) = (raise_at(&look), self.raise_of(style).unwrap_or(around.raise));
        own.position = (raise != raise_below).then(|| look.position.unwrap_or_default());
        let is_closer = is_kerned(&look);
        let is_below = self.is_kerned_by(style).unwrap_or(is_kerned(&around.look));
        own.kerning = kerning(is_closer).filter(|_| is_closer != is_below);
        if !own.is_empty() {
            self.tell_fonts(&own);
            let mut style = style_for("text");
            chars(&mut style, &own, raise, None);
            let name = self.auto(Kind::Text, style)?;
            out.start("text:span").say("text:style-name", &name);
            count += 1;
        }
        if let InlineKind::Text(text) = &inline.kind
            && text.contains(|c| matches!(c, '\u{f020}'..='\u{f0ff}'))
            && let Some(font) = &look.font
        {
            self.font(font, true);
        }
        Ok(count)
    }

    fn inline(
        &mut self,
        inline: &Inline,
        around: &Around,
        out: &mut Tags,
        line: &mut Line,
        flow: &mut Flow,
    ) -> Result<(), Error> {
        let has_more_before = line.has_more;
        // What is in a field is looked at by itself.
        line.has_more |= has_look(inline) && !matches!(inline.kind, InlineKind::Field(_));
        match &inline.kind {
            InlineKind::Text(text) => self.text(text, out, line)?,
            InlineKind::Bookmark(bookmark) => {
                let (tag, name) = match bookmark {
                    Bookmark::Start(name) => ("text:bookmark-start", name),
                    Bookmark::End(name) => ("text:bookmark-end", name),
                };
                out.start(tag).say("text:name", name).end();
                // The space before it stays the last one.
                return Ok(());
            }
            InlineKind::Tab => {
                out.start("text:tab").end();
            }
            InlineKind::LineBreak => {
                out.start("text:line-break").end();
            }
            InlineKind::Break(_) => {
                // In a field no paragraph can end, and elsewhere no page.
                self.lose(What::ParagraphFormat, How::Replaced);
                out.start("text:line-break").end();
            }
            InlineKind::Note(id) => {
                let look = self.chars_at(&inline.props, inline.style, around.paragraph);
                self.note(*id, raise_at(&look), out)?;
            }
            InlineKind::NoteNumber if std::mem::replace(&mut flow.needs_number, false) => {
                if has_more_before {
                    // The number is always the first there.
                    self.lose(What::Note, How::Approximated);
                }
                self.number_look(inline, around, flow.is_endnote);
                return Ok(());
            }
            InlineKind::NoteNumber if std::mem::replace(&mut flow.has_early_number, false) => return Ok(()),
            InlineKind::NoteNumber => {
                self.lose(What::Note, if flow.number.is_empty() { How::Dropped } else { How::Replaced });
                self.text(&flow.number, out, line)?;
                return Ok(());
            }
            InlineKind::Picture(placed) => self.picture(placed, out)?,
            InlineKind::Field(field) => {
                self.field(field, around, out, line, flow)?;
                line.has_more = true;
                return Ok(());
            }
            _ => {
                self.lose(What::Unknown, How::Dropped);
                return Ok(());
            }
        }
        if !matches!(inline.kind, InlineKind::Text(_)) {
            (line.is_after_space, line.space) = (false, None);
        }
        Ok(())
    }

    /// Text, in which a second space has to be said in another way.
    fn text(&mut self, text: &str, out: &mut Tags, line: &mut Line) -> Result<(), Error> {
        self.budget.work(text.len())?;
        if text.contains(|c: char| c.is_control() || matches!(c, '\u{fffe}' | '\u{ffff}')) {
            self.lose(What::Character, How::Dropped);
        }
        let mut rest = text;
        while !rest.is_empty() {
            let spaces = rest.len() - rest.trim_start_matches(' ').len();
            rest = &rest[spaces..];
            let mut more = spaces;
            if spaces > 0 && !line.is_after_space {
                more -= 1;
                out.text(" ");
                line.space = Some(out.len() - 1);
            }
            if more > 0 {
                out.start("text:s");
                if more > 1 {
                    out.say("text:c", &more.to_string());
                }
                out.end();
                line.space = None;
            }
            line.is_after_space |= spaces > 0;
            let end = rest.find(' ').unwrap_or(rest.len());
            if end > 0 {
                out.text(&rest[..end]);
                (line.is_after_space, line.space) = (false, None);
                rest = &rest[end..];
            }
        }
        Ok(())
    }

    /// Keeps what the number in a note looks like. All of them look as the first one does.
    fn number_look(&mut self, inline: &Inline, around: &Around, is_endnote: bool) {
        let style = inline
            .style
            .filter(|&id| self.document.style(id).is_some_and(|style| style.kind == StyleKind::Character));
        if style.is_none() && inline.props.is_empty() {
            return;
        }
        let look = self.chars_at(&inline.props, style, around.paragraph);
        let of_style = self.chars_of(style).map(|style| style.over(&around.look));
        let mut now = NumberLook {
            style,
            own: look.beyond(of_style.as_ref().unwrap_or(&around.look), &plain()),
            all: look.beyond(&around.look, &plain()),
            raise: raise_at(&look),
        };
        // The same height is another part of another size.
        now.all.position = (now.raise != around.raise).then(|| look.position.unwrap_or_default());
        let is_closer = is_kerned(&look);
        now.all.kerning = kerning(is_closer).filter(|_| is_closer != is_kerned(&around.look));
        let first = &mut self.note_looks[usize::from(is_endnote)].in_note;
        match first {
            Some(first) if *first != now => self.lose(What::CharacterFormat, How::Approximated),
            Some(_) => {}
            None => {
                self.tell_fonts(&now.all);
                self.note_looks[usize::from(is_endnote)].in_note = Some(now);
            }
        }
    }

    fn note(&mut self, id: NoteId, raise: Raise, out: &mut Tags) -> Result<(), Error> {
        let Some(note) = self.document.notes.get(id.0 as usize).filter(|_| !self.notes.contains(&id.0))
        else {
            self.lose(What::Note, How::Dropped);
            return Ok(());
        };
        self.budget.memory(16)?;
        self.notes.insert(id.0);
        let is_endnote = note.kind == NoteKind::Endnote;
        self.note_looks[usize::from(is_endnote)].has_low |= raise == Raise::default();
        let numbers = if is_endnote { &self.document.endnotes } else { &self.document.footnotes };
        let shown = match &note.mark {
            Some(mark) => mark.to_string(),
            None => {
                let count = &mut self.note_counts[usize::from(is_endnote)];
                *count += 1;
                numbers.kind.show(numbers.start.saturating_add(*count - 1), None)
            }
        };
        let name = format!("note{}", id.0 + 1);
        out.start("text:note").say("text:id", &name);
        out.say("text:note-class", if is_endnote { "endnote" } else { "footnote" });
        out.start("text:note-citation");
        if let Some(mark) = &note.mark {
            out.say("text:label", mark);
        }
        out.text(&shown).end();
        out.start("text:note-body");
        let mut flow =
            Flow { needs_number: true, number: shown, is_endnote, is_aside: true, ..Flow::default() };
        self.blocks(&note.blocks, out, &mut flow)?;
        out.end().end();
        Ok(())
    }

    fn field(
        &mut self,
        field: &Field,
        around: &Around,
        out: &mut Tags,
        line: &mut Line,
        flow: &mut Flow,
    ) -> Result<(), Error> {
        if let FieldKind::Link(to) = &field.kind {
            if line.is_in_link || to.is_empty() {
                self.lose(What::Field, How::Replaced);
                return self.inlines(&field.result, around, out, line, flow);
            }
            line.is_in_link = true;
            out.start("text:a").say("xlink:type", "simple").say("xlink:href", to);
            let style = field.result.iter().find(|one| has_look(one)).and_then(|first| first.style);
            if let Some(name) = self
                .name_of(style, StyleKind::Character)
                .filter(|_| field.result.iter().all(|one| one.style == style || !has_look(one)))
            {
                out.say("text:style-name", name).say("text:visited-style-name", name);
            }
            self.inlines(&field.result, around, out, line, flow)?;
            out.end();
            line.is_in_link = false;
            return Ok(());
        }
        let known = match &field.kind {
            FieldKind::Word(instruction) => field::known(instruction),
            _ => None,
        };
        match (&field.kind, known) {
            (FieldKind::PageNumber, _) => {
                out.start("text:page-number").say("text:select-page", "current");
            }
            (FieldKind::PageCount, _) => {
                out.start("text:page-count");
            }
            (FieldKind::Date, _) => {
                out.start("text:date");
            }
            (FieldKind::Time, _) => {
                out.start("text:time");
            }
            (_, Some(Known::Page(kind))) => {
                let name = number_name(kind);
                out.start("text:page-number").say("text:select-page", "current");
                out.say("style:num-format", name.unwrap_or("1"));
                if is_letter(name) {
                    out.say("style:num-letter-sync", "true");
                }
            }
            (_, Some(Known::File { is_whole })) => {
                let display = if is_whole { "full" } else { "name-and-extension" };
                out.start("text:file-name").say("text:display", display);
            }
            (_, Some(Known::Simple(name))) => {
                out.start(name);
            }
            (_, Some(Known::Reference { name, is_page })) => {
                out.start("text:bookmark-ref").say("text:ref-name", name);
                out.say("text:reference-format", if is_page { "page" } else { "text" });
            }
            _ => {
                self.lose(What::Field, How::Replaced);
                return self.inlines(&field.result, around, out, line, flow);
            }
        }
        // It has only letters, of one look.
        let mut text = String::new();
        let first = field.result.iter().find(|one| has_look(one));
        let mut is_plain = true;
        for one in &field.result {
            is_plain &= first.is_some_and(|first| (first.style, &first.props) == (one.style, &one.props));
            is_plain &= matches!(one.kind, InlineKind::Text(_));
            text_of(one, &mut text, 0);
        }
        if !is_plain && !field.result.is_empty() {
            self.lose(What::Field, How::Approximated);
        }
        self.budget.memory(text.len())?;
        out.text(&text).end();
        (line.is_after_space, line.space) = (false, None);
        Ok(())
    }

    // Pictures.

    fn picture(&mut self, placed: &PlacedPicture, out: &mut Tags) -> Result<(), Error> {
        let Some(picture) = self.document.pictures.get(placed.picture.0 as usize) else {
            self.lose(What::Picture, How::Dropped);
            return Ok(());
        };
        let natural = picture.natural_size();
        let PlacedPicture { width, height, crop, .. } = placed;
        let is_whole = *crop == Sides::default();
        let mut style = style_for("graphic");
        style
            .start("style:graphic-properties")
            .say("style:vertical-pos", "top")
            .say("style:vertical-rel", "baseline");
        // What is shown, without a word of it: all of the picture in its own size.
        let shown = |said: Option<Length>, own: Option<Length>, cut: Length| {
            // Of one of which nothing is left, the size is not that.
            let own = own.map(|own| if own > cut { own - cut } else { own });
            said.or(own).filter(|size| *size > Length::ZERO)
        };
        let width = shown(*width, natural.map(|of| of[0]), crop.left + crop.right);
        let height = shown(*height, natural.map(|of| of[1]), crop.top + crop.bottom);
        match (natural, width, height) {
            _ if is_whole => {}
            (Some([of_width, of_height]), Some(width), Some(height)) => {
                // The file says it in the picture's own size.
                let cut = |cut: Length, shown: Length, both: Length, of: Length| {
                    let all = (shown + both).max(Length::from_smallest(1));
                    length_text(of.scaled(cut.smallest(), all.smallest()))
                };
                let (across, down) = (crop.left + crop.right, crop.top + crop.bottom);
                let sides = [
                    cut(crop.top, height, down, of_height),
                    cut(crop.right, width, across, of_width),
                    cut(crop.bottom, height, down, of_height),
                    cut(crop.left, width, across, of_width),
                ];
                style.say("fo:clip", &format!("rect({})", sides.join(", ")));
            }
            _ => self.lose(What::Picture, How::Approximated),
        }
        let Some(name) = self.picture_part(placed.picture.0, picture, (width, height))? else {
            self.lose(What::Picture, How::Dropped);
            return Ok(());
        };
        let style = self.auto(Kind::Graphic, style)?;
        let title = format!("Picture{}", self.id());
        out.start("draw:frame").say("draw:style-name", &style).say("draw:name", &title);
        out.say("text:anchor-type", "as-char");
        if let Some(width) = width {
            out.say_length("svg:width", width);
        }
        if let Some(height) = height {
            out.say_length("svg:height", height);
        }
        out.start("draw:image").say("xlink:href", &name).say("xlink:type", "simple");
        out.say("xlink:show", "embed").say("xlink:actuate", "onLoad").end();
        if let Some(description) = &placed.description {
            out.start("svg:desc").text(description).end();
        }
        out.end();
        Ok(())
    }

    /// Puts a picture in the file, once. The name of its part.
    fn picture_part(
        &mut self,
        number: u32,
        picture: &Picture,
        shown: (Option<Length>, Option<Length>),
    ) -> Result<Option<String>, Error> {
        if let Some(known) = self.pictures.get(&number) {
            return Ok(known.clone());
        }
        let name = picture::name(picture.kind).filter(|_| !picture.data.is_empty());
        let name = name.map(|end| format!("Pictures/{}.{end}", number + 1));
        if let Some(name) = &name {
            self.budget.memory(picture.data.len().saturating_add(1000))?;
            self.budget.work(picture.data.len())?;
            let inch = Length::points(72);
            let shown = (shown.0.unwrap_or(inch), shown.1.unwrap_or(inch));
            let data = picture::to_file(picture.kind, &picture.data, shown);
            self.parts.push(Part { name: name.clone(), data });
        }
        self.pictures.insert(number, name.clone());
        Ok(name)
    }
}

/// A paragraph, or the part of it that is on one page.
struct Piece<'p> {
    style: Option<StyleId>,
    props: &'p ParaProps,
    mark: &'p CharProps,
    item: Option<Item>,
    before: Option<Break>,
    /// What is in it, one after the other.
    inlines: [&'p [Inline]; 3],
}

/// Whether something shows, and so looks like something.
fn has_look(inline: &Inline) -> bool {
    !matches!(inline.kind, InlineKind::Bookmark(_))
}

/// All letters of something in a paragraph.
fn text_of(inline: &Inline, out: &mut String, depth: usize) {
    match &inline.kind {
        InlineKind::Text(text) => out.push_str(text),
        InlineKind::Tab => out.push('\t'),
        InlineKind::LineBreak | InlineKind::Break(_) => out.push(' '),
        InlineKind::Field(field) if depth < 100 => {
            field.result.iter().for_each(|one| text_of(one, out, depth + 1))
        }
        _ => {}
    }
}
