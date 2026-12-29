//! Text: paragraphs and what is in them.

use std::collections::HashMap;
use std::sync::Arc;

use docmeleon_core::{Error, How, Length, What};
use docmeleon_packing::charset;
use docmeleon_packing::xml::{Element, Event, Xml};
use docmeleon_text::{
    Block, Bookmark, Break, CharProps, Counter, Field, FieldKind, Inline, InlineKind, Label, Note, NoteId,
    NoteKind, Paragraph, StyleId, StyleKind,
};

use super::Reader;
use super::lists::{Counts, Place};
use super::styles::{OfCharacters, tabs_of};
use crate::names::{Names, Of};
use crate::props::{Said, plain, value};

/// The character set of Windows for the west.
const WINDOWS: u16 = 1252;
/// How many levels of headings a list of contents has.
const CONTENTS_LEVELS: usize = 4;

/// What a text is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Where {
    Body,
    /// A header or a footer.
    Band,
    Note,
}

/// A text that is counted by itself.
pub(super) struct Flow {
    place: Where,
    counts: Counts,
    /// How deep it is in tables, frames and notes.
    pub(super) depth: usize,
    /// How wide the place for a table is.
    pub(super) room: Length,
}

impl Flow {
    pub(super) fn new(place: Where, room: Length) -> Flow {
        Flow { place, counts: Counts::default(), depth: 0, room }
    }
}

/// The places with names.
#[derive(Default)]
pub(super) struct Bookmarks {
    /// Whether each has ended.
    known: HashMap<String, bool>,
}

/// What letters are like at a place in a paragraph.
#[derive(Clone, Default)]
struct Look {
    style: Option<StyleId>,
    props: CharProps,
}

/// A paragraph that is being read.
#[derive(Default)]
pub(super) struct Line {
    pub(super) inlines: Vec<Inline>,
    /// Frames and tables that stood in it, and come after it.
    after: Vec<Block>,
    /// A line of the file ended here. It is a space if there is more text.
    has_line_end: bool,
    /// The look of the field for the number of the list, if there was one, and that number.
    label: Option<CharProps>,
    number: Option<Label>,
    /// Its place in a list, as long as it was not counted there.
    place: Option<Place>,
    /// The style of the paragraph.
    style: Option<StyleId>,
    /// How the mark of the next note looks.
    note: Option<Look>,
    /// How many elements it is in.
    depth: usize,
    is_in_link: bool,
}

impl Line {
    fn is_empty(&self) -> bool {
        self.inlines.is_empty() && self.after.is_empty() && self.label.is_none()
    }
}

impl<'a> Reader<'a> {
    /// Reads paragraphs and tables up to the end of what they are in. There is always one.
    pub(super) fn blocks(&mut self, xml: &mut Xml<'a, Of>, flow: &mut Flow) -> Result<Vec<Block>, Error> {
        self.budget.depth(flow.depth)?;
        let mut blocks = Vec::new();
        // Text that is in no paragraph.
        let mut loose = Line::default();
        while let Some(event) = xml.next() {
            self.place = xml.place();
            match event {
                Event::End => break,
                Event::Start(element) if matches!(element.known(), "p" | "table" | "frame" | "toc") => {
                    self.tell_unknown(&element);
                    self.end_line(&mut loose, &mut blocks)?;
                    self.block(xml, element, flow, &mut blocks)?;
                }
                Event::Text(text) if loose.is_empty() && text.trim().is_empty() => {}
                event => self.inline(xml, event, &mut loose, &Look::default(), flow)?,
            }
        }
        self.end_line(&mut loose, &mut blocks)?;
        if blocks.is_empty() {
            self.budget.memory(2 * size_of::<Block>())?;
            blocks.push(Block::Paragraph(Paragraph::default()));
        }
        Ok(blocks)
    }

    fn end_line(&mut self, loose: &mut Line, blocks: &mut Vec<Block>) -> Result<(), Error> {
        if loose.is_empty() {
            return Ok(());
        }
        let line = std::mem::take(loose);
        let paragraph =
            Paragraph { style: self.styles.usual(), inlines: line.inlines, ..Paragraph::default() };
        self.budget.memory(2 * size_of::<Block>())?;
        blocks.push(Block::Paragraph(paragraph));
        blocks.extend(line.after);
        Ok(())
    }

    /// Reads a paragraph, a table or a frame that has just started.
    pub(super) fn block(
        &mut self,
        xml: &mut Xml<'a, Of>,
        element: Element<'a, Of>,
        flow: &mut Flow,
        blocks: &mut Vec<Block>,
    ) -> Result<(), Error> {
        match element.known() {
            "table" => self.table(xml, &element, flow, blocks),
            "frame" => self.frame(xml, &element, flow, blocks),
            "toc" => self.contents(xml, &element, blocks),
            _ => self.paragraph(xml, &element, flow, blocks),
        }
    }

    fn paragraph(
        &mut self,
        xml: &mut Xml<'a, Of>,
        element: &Element<'a, Of>,
        flow: &mut Flow,
        blocks: &mut Vec<Block>,
    ) -> Result<(), Error> {
        let style = self.style_of_paragraph(element.attr("style"))?;
        let said = self.said(element.attr("props").unwrap_or_default())?;
        self.budget.memory(2 * size_of::<Block>() + tabs_of(&said.paras))?;
        let mut line = Line { style, place: self.place_in_list(element, style, &said), ..Line::default() };
        // Some paragraphs, such as those of notes, name a style of characters.
        let own = element.attr("style").and_then(|name| self.styles.named(name));
        let own = own.filter(|id| self.document.styles[id.0 as usize].kind == StyleKind::Character);
        let look = Look { style: own, props: said.chars.clone() };
        while let Some(event) = xml.next() {
            if event == Event::End {
                break;
            }
            self.inline(xml, event, &mut line, &look, flow)?;
        }
        self.count(&mut line, flow)?;
        let mut paragraph = Paragraph { style, props: said.paras.clone(), ..Paragraph::default() };
        paragraph.label = line.number.take();
        paragraph.mark = line.label.take().unwrap_or_else(|| said.chars.clone());
        paragraph.inlines = line.inlines;
        blocks.push(Block::Paragraph(paragraph));
        blocks.append(&mut line.after);
        Ok(())
    }

    /// Which list a paragraph says it is in.
    fn place_in_list(&self, element: &Element<Of>, style: Option<StyleId>, said: &Said) -> Option<Place> {
        let name = |name: &str| element.attr(name).filter(|id| !matches!(*id, "" | "0")).map(str::to_owned);
        let id = name("listid")?;
        let mut words = said.list.clone();
        if let Some(below) = self.styles.list(style) {
            words.kind = words.kind.or_else(|| below.kind.clone());
            words.start = words.start.or(below.start);
            words.label = words.label.or_else(|| below.label.clone());
            words.between = words.between.or_else(|| below.between.clone());
            words.font = words.font.or_else(|| below.font.clone());
        }
        Some(Place { id, parent: name("parentid"), words, paras: said.paras.clone() })
    }

    /// Counts a paragraph in its list. It comes before those that stand in it.
    fn count(&mut self, line: &mut Line, flow: &mut Flow) -> Result<(), Error> {
        if line.label.is_some()
            && let Some(place) = line.place.take()
        {
            line.number = self.label(place, line, &mut flow.counts)?;
        }
        Ok(())
    }

    /// Reads what comes next in a paragraph.
    fn inline(
        &mut self,
        xml: &mut Xml<'a, Of>,
        event: Event<'a, Of>,
        line: &mut Line,
        around: &Look,
        flow: &mut Flow,
    ) -> Result<(), Error> {
        let element = match event {
            Event::End => return Ok(()),
            Event::Text(text) => return self.text(&text, line, around),
            Event::Start(element) => element,
        };
        self.place = xml.place();
        if element.of != Of::Abi {
            self.lose(What::Unknown, How::Dropped);
            xml.skip();
            return Ok(());
        }
        self.tell_unknown(&element);
        let look = match element.known() {
            // What these say is not said of letters.
            "image" | "bookmark" | "table" | "frame" | "toc" | "p" => around.clone(),
            _ => self.look(&element, around, line)?,
        };
        match element.known() {
            "c" => return self.inside(xml, line, &look, flow),
            "a" => return self.link(xml, &element, line, &look, flow),
            "br" => self.push(line, &look, InlineKind::LineBreak)?,
            "pbr" | "cbr" => {
                if flow.place == Where::Body && flow.depth == 0 {
                    let kind = if element.known() == "pbr" { Break::Page } else { Break::Column };
                    self.push(line, &look, InlineKind::Break(kind))?;
                } else {
                    self.lose(What::Section, How::Dropped);
                }
            }
            "field" => self.field(&element, line, look, flow)?,
            "image" => {
                if let Some(kind) = self.picture(&element, element.attr("dataid"), ["width", "height"])? {
                    self.push(line, &look, kind)?;
                }
            }
            "bookmark" => self.bookmark(&element, line, flow)?,
            "foot" | "endnote" => return self.note(xml, &element, line, look, flow),
            "table" | "frame" | "toc" | "p" => {
                self.count(line, flow)?;
                let mut after = std::mem::take(&mut line.after);
                let depth = flow.depth;
                flow.depth += line.depth + 1;
                self.budget.depth(flow.depth)?;
                self.block(xml, element, flow, &mut after)?;
                flow.depth = depth;
                line.after = after;
                return Ok(());
            }
            _ => {
                // What it is, is lost, and the text in it is not.
                self.lose(What::Unknown, How::Approximated);
                return self.inside(xml, line, &look, flow);
            }
        }
        xml.skip();
        Ok(())
    }

    /// Reads what is in an element of a paragraph.
    fn inside(
        &mut self,
        xml: &mut Xml<'a, Of>,
        line: &mut Line,
        look: &Look,
        flow: &mut Flow,
    ) -> Result<(), Error> {
        line.depth += 1;
        self.budget.depth(flow.depth + line.depth)?;
        while let Some(event) = xml.next() {
            if event == Event::End {
                break;
            }
            self.inline(xml, event, line, look, flow)?;
        }
        line.depth -= 1;
        Ok(())
    }

    /// Tells of what an element says that is not known here. How the program writes what was changed is not known: all text is read.
    fn tell_unknown(&mut self, element: &Element<Of>) {
        match element.unknown() {
            Some(name) if name.starts_with("revision") => self.lose(What::Revision, How::Approximated),
            Some(_) => self.lose(What::Unknown, How::Dropped),
            None => {}
        }
    }

    /// What letters are like in an element.
    fn look(&mut self, element: &Element<Of>, around: &Look, line: &Line) -> Result<Look, Error> {
        let mut look = around.clone();
        if let Some(name) = element.attr("style") {
            match self.style_of_characters(name)? {
                OfCharacters::Style(id) => look.style = Some(id),
                OfCharacters::Like(id, like) if line.style != Some(id) => look.props = like.over(&look.props),
                _ => {}
            }
        }
        if let Some(props) = element.attr("props") {
            look.props = self.said(props)?.chars.over(&look.props);
        }
        Ok(look)
    }

    /// Puts something in a paragraph.
    fn push(&mut self, line: &mut Line, look: &Look, kind: InlineKind) -> Result<(), Error> {
        self.end_of_line(line, look)?;
        self.budget.memory(2 * size_of::<Inline>())?;
        line.inlines.push(Inline { style: look.style, props: look.props.clone(), kind, own: Vec::new() });
        Ok(())
    }

    /// Puts a space where a line of the file ended, now that something comes after it.
    fn end_of_line(&mut self, line: &mut Line, look: &Look) -> Result<(), Error> {
        if std::mem::take(&mut line.has_line_end) && !line.inlines.is_empty() {
            self.letters(line, look, " ")?;
        }
        Ok(())
    }

    fn letters(&mut self, line: &mut Line, look: &Look, text: &str) -> Result<(), Error> {
        self.budget.memory(2 * text.len())?;
        if let Some(Inline { style, props, kind: InlineKind::Text(before), .. }) = line.inlines.last_mut()
            && *style == look.style
            && *props == look.props
        {
            before.push_str(text);
            return Ok(());
        }
        self.budget.memory(2 * size_of::<Inline>() + 16)?;
        let kind = InlineKind::Text(text.to_owned());
        line.inlines.push(Inline { style: look.style, props: look.props.clone(), kind, own: Vec::new() });
        Ok(())
    }

    fn text(&mut self, text: &str, line: &mut Line, look: &Look) -> Result<(), Error> {
        let mut rest = text;
        while !rest.is_empty() {
            if line.has_line_end {
                // Files that people wrote have their text on lines of their own, moved in.
                rest = rest.trim_start_matches([' ', '\t', '\n', '\r']);
            }
            let end = rest.find(char::is_control).unwrap_or(rest.len());
            if end > 0 {
                self.end_of_line(line, look)?;
                self.letters(line, look, &rest[..end])?;
            }
            let mut after = rest[end..].chars();
            match after.next() {
                Some('\t') => self.push(line, look, InlineKind::Tab)?,
                Some('\n') => line.has_line_end = true,
                Some('\r') | None => {}
                // Letters of Windows that a program took for others.
                Some(c) => match charset::decode(WINDOWS, &[c as u8]).chars().next() {
                    Some(letter) if c as u32 > 0x7f && !letter.is_control() => {
                        self.end_of_line(line, look)?;
                        self.letters(line, look, letter.encode_utf8(&mut [0; 4]))?;
                    }
                    _ => self.lose(What::Character, How::Dropped),
                },
            }
            rest = after.as_str();
        }
        Ok(())
    }

    fn link(
        &mut self,
        xml: &mut Xml<'a, Of>,
        element: &Element<'a, Of>,
        line: &mut Line,
        look: &Look,
        flow: &mut Flow,
    ) -> Result<(), Error> {
        let to =
            element.get_in(Of::Xlink, "href").or_else(|| element.attr("href")).unwrap_or_default().trim();
        if to.is_empty() || line.is_in_link {
            return self.inside(xml, line, look, flow);
        }
        self.end_of_line(line, look)?;
        self.budget.memory(4 * to.len())?;
        // Some versions wrote the colon of an address as they did signs in it that cannot stand there.
        let to = match to.split_once("%3a//") {
            Some((kind, rest)) if kind.bytes().all(|b| b.is_ascii_alphanumeric()) => {
                format!("{kind}://{rest}")
            }
            _ => to.to_owned(),
        };
        let before = std::mem::take(&mut line.inlines);
        line.is_in_link = true;
        self.inside(xml, line, look, flow)?;
        line.is_in_link = false;
        let result = std::mem::replace(&mut line.inlines, before);
        if result.is_empty() {
            return Ok(());
        }
        let kind = FieldKind::Link(to);
        self.push(line, look, InlineKind::Field(Field { kind, result }))
    }

    fn field(
        &mut self,
        element: &Element<'a, Of>,
        line: &mut Line,
        look: Look,
        flow: &Flow,
    ) -> Result<(), Error> {
        let name = element.attr("type").unwrap_or_default();
        let kind = match name {
            "list_label" => {
                if line.inlines.is_empty() && line.after.is_empty() && line.label.is_none() {
                    line.label = Some(look.props);
                }
                return Ok(());
            }
            "footnote_ref" | "endnote_ref" => {
                line.note = Some(look);
                return Ok(());
            }
            "footnote_anchor" | "endnote_anchor" => {
                if flow.place == Where::Note {
                    self.push(line, &look, InlineKind::NoteNumber)?;
                }
                return Ok(());
            }
            "page_number" => FieldKind::PageNumber,
            "page_count" => FieldKind::PageCount,
            _ if name.starts_with("date") => FieldKind::Date,
            _ if name.starts_with("time") => FieldKind::Time,
            _ => {
                self.lose(What::Field, How::Dropped);
                return Ok(());
            }
        };
        if !matches!(name, "page_number" | "page_count" | "date" | "time") {
            // One that is written in a certain way.
            self.lose(What::Field, How::Approximated);
        }
        self.push(line, &look, InlineKind::Field(Field { kind, result: Vec::new() }))
    }

    fn bookmark(&mut self, element: &Element<'a, Of>, line: &mut Line, flow: &Flow) -> Result<(), Error> {
        let name = element.attr("name").unwrap_or_default();
        let is_end = element.attr("type") == Some("end");
        let known = self.bookmarks.known.get_mut(name);
        // Those in headers would be there as often as these are.
        let is_right = match known {
            Some(has_ended) => is_end && !std::mem::replace(has_ended, true),
            None => !is_end && flow.place != Where::Band,
        };
        if name.is_empty() || !is_right {
            self.lose(What::Bookmark, How::Dropped);
            return Ok(());
        }
        self.budget.memory(3 * name.len() + 100)?;
        let shared: Arc<str> = name.into();
        let bookmark = if is_end { Bookmark::End(shared) } else { Bookmark::Start(shared) };
        if !is_end {
            self.bookmarks.known.insert(name.to_owned(), false);
        }
        self.push(line, &Look::default(), InlineKind::Bookmark(bookmark))
    }

    /// Those that did not end end with the text.
    pub(super) fn end_bookmarks(&mut self) {
        let mut open: Vec<_> = self.bookmarks.known.iter().filter(|(_, has_ended)| !**has_ended).collect();
        open.sort_unstable();
        let blocks = self.document.sections.last_mut().map(|section| &mut section.blocks);
        let last = blocks.and_then(|blocks| {
            blocks.iter_mut().rev().find_map(|block| match block {
                Block::Paragraph(paragraph) => Some(&mut paragraph.inlines),
                Block::Table(_) => None,
            })
        });
        if let Some(inlines) = last {
            inlines.extend(
                open.iter()
                    .map(|(name, _)| Inline::new(InlineKind::Bookmark(Bookmark::End(name.as_str().into())))),
            );
        }
    }

    fn note(
        &mut self,
        xml: &mut Xml<'a, Of>,
        element: &Element<'a, Of>,
        line: &mut Line,
        look: Look,
        flow: &mut Flow,
    ) -> Result<(), Error> {
        let depth = flow.depth + line.depth + 1;
        self.budget.depth(depth)?;
        if flow.place != Where::Body {
            // A note in another or in a header, where there can be none.
            self.lose(What::Note, How::Approximated);
            self.count(line, flow)?;
            let before = std::mem::replace(&mut flow.depth, depth);
            let blocks = self.blocks(xml, flow)?;
            flow.depth = before;
            line.after.extend(blocks);
            return Ok(());
        }
        let kind = if element.known() == "foot" { NoteKind::Footnote } else { NoteKind::Endnote };
        let mut inner = Flow::new(Where::Note, flow.room);
        inner.depth = depth;
        let mut blocks = self.blocks(xml, &mut inner)?;
        self.show_labels(&mut blocks, &mut Counter::new())?;
        self.budget.memory(2 * size_of::<Note>())?;
        let id = NoteId(self.document.notes.len() as u32);
        self.document.notes.push(Note { kind, blocks, ..Note::default() });
        let look = line.note.take().unwrap_or(look);
        self.push(line, &look, InlineKind::Note(id))
    }

    /// A list of what is in the document. The program makes it when it shows the document: the file has what goes into it only.
    fn contents(
        &mut self,
        xml: &mut Xml<'a, Of>,
        element: &Element<'a, Of>,
        blocks: &mut Vec<Block>,
    ) -> Result<(), Error> {
        let props = element.attr("props").unwrap_or_default();
        self.budget.memory(4 * size_of::<Block>() + 4 * size_of::<Inline>() + 2 * props.len() + 100)?;
        let heading = value(props, "toc-heading").map(plain).filter(|text| !text.is_empty());
        if let Some(text) = heading.filter(|_| value(props, "toc-has-heading") != Some("0")) {
            let style = self.style_of_paragraph(value(props, "toc-heading-style"))?;
            blocks.push(Block::Paragraph(Paragraph {
                style,
                inlines: vec![Inline::text(text)],
                ..Paragraph::default()
            }));
        }
        let kind = FieldKind::Word(format!("TOC \\o \"1-{CONTENTS_LEVELS}\""));
        let field = Inline::new(InlineKind::Field(Field { kind, result: Vec::new() }));
        let style = self.styles.usual();
        blocks.push(Block::Paragraph(Paragraph { style, inlines: vec![field], ..Paragraph::default() }));
        self.lose(What::Field, How::Approximated);
        xml.skip();
        Ok(())
    }

    /// Something that stands beside the text or on it: it goes into the text.
    fn frame(
        &mut self,
        xml: &mut Xml<'a, Of>,
        element: &Element<'a, Of>,
        flow: &mut Flow,
        blocks: &mut Vec<Block>,
    ) -> Result<(), Error> {
        self.budget.depth(flow.depth + 1)?;
        let props = element.attr("props").unwrap_or_default();
        if value(props, "frame-type") == Some("image") {
            let name = element.attr("strux-image-dataid");
            if let Some(kind) = self.picture(element, name, ["frame-width", "frame-height"])? {
                self.lose(What::Picture, How::Approximated);
                self.budget.memory(2 * (size_of::<Block>() + size_of::<Inline>()))?;
                blocks.push(Block::Paragraph(Paragraph {
                    inlines: vec![Inline::new(kind)],
                    ..Paragraph::default()
                }));
            }
            xml.skip();
            return Ok(());
        }
        self.lose(What::Object, How::Approximated);
        flow.depth += 1;
        let mut inner = self.blocks(xml, flow)?;
        flow.depth -= 1;
        blocks.append(&mut inner);
        Ok(())
    }
}
