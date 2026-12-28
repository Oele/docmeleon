//! Text: paragraphs and what is in them.

use std::rc::Rc;
use std::sync::Arc;

use docmeleon_core::{Error, How, What};
use docmeleon_packing::xml::{Element, Event, Xml};
use docmeleon_text::{
    Block, Bookmark, Break, CharProps, Field, FieldKind, Inline, InlineKind, Note, NoteId, NoteKind,
    Paragraph, StyleId,
};

use super::Reader;
use super::chars::{Look, Script, first_script};
use super::list::{At, Fresh, Lists, number_kind};
use super::pages::Turn;
use super::sheet::{Family, Resolved};
use crate::names::Of;
use crate::{field, units};

/// What a stretch of text is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Where {
    /// The text itself.
    Body,
    /// A header or a footer.
    Band,
    Note,
}

/// A stretch of text that is counted by itself.
pub(super) struct Flow {
    pub(super) place: Where,
    pub(super) lists: Lists,
    /// The list that the text is in.
    at: Option<At>,
    /// An item that has started and has no paragraph yet.
    fresh: Option<Fresh>,
    /// The next paragraph starts on a new page, or in a new column.
    turn: Option<Break>,
    /// How deep it is in tables and frames: these start no page.
    pub(super) within: usize,
    /// It is in a part that is not shown.
    is_hidden: bool,
}

impl Flow {
    pub(super) fn new(place: Where) -> Flow {
        let lists = Lists::default();
        Flow { place, lists, at: None, fresh: None, turn: None, within: 0, is_hidden: false }
    }

    /// Whether text here is on pages, and can start one.
    pub(super) fn is_on_pages(&self) -> bool {
        self.place == Where::Body && self.within == 0
    }

    /// Goes into a table or a frame. What was there has to be given back.
    pub(super) fn go_in(&mut self) -> (Option<At>, Option<Fresh>, Option<Break>) {
        self.within += 1;
        (self.at.take(), self.fresh.take(), self.turn.take())
    }

    pub(super) fn go_out(&mut self, (at, fresh, turn): (Option<At>, Option<Fresh>, Option<Break>)) {
        self.within -= 1;
        (self.at, self.fresh, self.turn) = (at, fresh, turn);
    }
}

/// What letters look like at a place in a paragraph.
#[derive(Clone)]
pub(super) struct Looks {
    look: Rc<Look>,
    /// The nearest style that the document has.
    style: Option<StyleId>,
    /// What the document says of all letters in the paragraph, and there with that style.
    paragraph: Rc<CharProps>,
    below: Rc<CharProps>,
    /// What they say themselves, if they are Western.
    props: Rc<CharProps>,
}

/// Where the last space was, of which there can be only one in a row.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Space {
    /// A space here means nothing: another one was before it, or nothing.
    IsThere,
    /// One here is one.
    Counts,
}

/// A paragraph that is being read.
pub(super) struct Line {
    pub(super) inlines: Vec<Inline>,
    /// Text that stood in frames, and comes after the paragraph.
    pub(super) boxes: Vec<Block>,
    space: Space,
    /// The last space was one in the file only: a line that ends there.
    has_line_end: bool,
    script: Script,
    /// What letters would look like in the last span that has none.
    nothing: Option<Rc<Look>>,
}

impl Line {
    fn new() -> Line {
        let (inlines, boxes) = (Vec::new(), Vec::new());
        Line {
            inlines,
            boxes,
            space: Space::IsThere,
            has_line_end: false,
            script: Script::Western,
            nothing: None,
        }
    }

    pub(super) fn put(&mut self, kind: InlineKind, looks: &Looks) {
        self.space = Space::Counts;
        self.inlines.push(looks.inline(kind));
    }
}

impl Looks {
    fn inline(&self, kind: InlineKind) -> Inline {
        Inline { style: self.style, props: (*self.props).clone(), kind, own: Vec::new() }
    }
}

/// What a thing in a paragraph is that only a word tells.
fn is_mark(name: &str) -> bool {
    matches!(name, "bookmark" | "bookmark-start" | "bookmark-end")
        || name.starts_with("reference-mark")
        || name.starts_with("change")
        || name.contains("index-mark")
        || name.starts_with("toc-mark")
        || name == "soft-page-break"
}

impl<'a> Reader<'a> {
    /// What stands between the start of an element and its end, as blocks.
    pub(super) fn blocks(
        &mut self,
        xml: &mut Xml<'a, Of>,
        out: &mut Vec<Block>,
        flow: &mut Flow,
    ) -> Result<(), Error> {
        self.enter()?;
        while let Some(event) = xml.next() {
            match event {
                Event::Start(element) => self.block(xml, &element, out, flow)?,
                Event::End => break,
                Event::Text(_) => {}
            }
        }
        self.leave();
        Ok(())
    }

    pub(super) fn block(
        &mut self,
        xml: &mut Xml<'a, Of>,
        element: &Element<'a, Of>,
        out: &mut Vec<Block>,
        flow: &mut Flow,
    ) -> Result<(), Error> {
        self.budget.work(10)?;
        match (element.of, element.name) {
            (Of::Text, "p" | "h") => self.paragraph(xml, element, out, flow)?,
            (Of::Text, "list") => {
                let around = flow.at.clone();
                flow.at = Some(flow.lists.start(element, around.as_ref()));
                self.budget.memory(300)?;
                self.blocks(xml, out, flow)?;
                flow.at = around;
            }
            (Of::Text, "list-item") => {
                flow.fresh = Some(Fresh::start(element));
                self.blocks(xml, out, flow)?;
                flow.fresh = None;
            }
            (Of::Text, "list-header") => {
                flow.fresh = None;
                self.blocks(xml, out, flow)?;
            }
            (Of::Text, "numbered-paragraph") => {
                let around = flow.at.take();
                let mut at = flow.lists.start(element, None);
                let level = element.get("level").and_then(units::whole).unwrap_or(1);
                at.set_level(level);
                (flow.at, flow.fresh) = (Some(at), Some(Fresh::start(element)));
                self.blocks(xml, out, flow)?;
                (flow.at, flow.fresh) = (around, None);
            }
            (Of::Text, "section") => self.stretch_of_text(xml, element, out, flow)?,
            (Of::Text, "index-body" | "index-title" | "table") | (Of::Office, "text") => {
                self.blocks(xml, out, flow)?
            }
            (Of::Text, name) if is_index(name) => {
                // The text of it is as it was when it was made last.
                self.lose(What::Field, How::Replaced);
                self.blocks(xml, out, flow)?;
            }
            (Of::Table, "table") => self.table(xml, element, out, flow)?,
            (Of::Text, "tracked-changes") => self.changes(xml),
            (Of::Text, name) if name.ends_with("-decls") || name.ends_with("-source") || is_mark(name) => {
                xml.skip()
            }
            (Of::Text, "alphabetical-index-auto-mark-file") => xml.skip(),
            (Of::Office, "forms") => {
                if xml.node(element.clone()).children.iter().any(|form| !form.children.is_empty()) {
                    self.lose(What::Object, How::Dropped);
                }
            }
            (Of::Office, "annotation" | "annotation-end") => self.comment(xml, element),
            (Of::Draw, _) => {
                // It hangs on a page, and gets a paragraph for itself.
                let looks = self.looks(&Resolved::default());
                let mut line = Line::new();
                self.drawing(xml, element, &mut line, &looks, flow)?;
                self.end_line(line, Paragraph::default(), out)?;
            }
            (Of::Text | Of::Office | Of::Table | Of::Style | Of::LibreOffice | Of::Other, _) => {
                self.lose(What::Unknown, How::Dropped);
                // There may be text in it.
                self.blocks(xml, out, flow)?;
            }
            _ => xml.skip(),
        }
        Ok(())
    }

    /// Tells how many changes were tracked. Text that was taken out stands here, and what was put in is in the text.
    fn changes(&mut self, xml: &mut Xml<'a, Of>) {
        let depth = xml.depth();
        while xml.depth() >= depth
            && let Some(event) = xml.next()
        {
            if matches!(event, Event::Start(element) if element.is(Of::Text, "changed-region")) {
                self.lose(What::Revision, How::Dropped);
            }
        }
    }

    /// A stretch of text with a style of its own, which may have other columns.
    fn stretch_of_text(
        &mut self,
        xml: &mut Xml<'a, Of>,
        element: &Element<'a, Of>,
        out: &mut Vec<Block>,
        flow: &mut Flow,
    ) -> Result<(), Error> {
        let was_hidden = flow.is_hidden;
        flow.is_hidden |= element.get("display") == Some("none");
        let stretch = self.stretch_of(element.get("style-name"));
        if flow.is_on_pages() {
            let before = self.stretch(Some(stretch));
            self.blocks(xml, out, flow)?;
            self.stretch(before);
        } else {
            if stretch.count > 1 {
                self.lose(What::Section, How::Approximated);
            }
            self.blocks(xml, out, flow)?;
        }
        flow.is_hidden = was_hidden;
        Ok(())
    }

    /// What letters look like that say nothing themselves in a paragraph.
    pub(super) fn looks(&mut self, resolved: &Resolved) -> Looks {
        let props = resolved.look.chars.without(&resolved.chars_below);
        let below = Rc::new(resolved.chars_below.clone());
        Looks {
            look: Rc::new(resolved.look.clone()),
            style: None,
            paragraph: below.clone(),
            below,
            props: Rc::new(props),
        }
    }

    /// What they look like with a style for characters over it.
    fn looks_in(&mut self, around: &Looks, name: Option<&str>) -> Result<Looks, Error> {
        let Some(name) = name.filter(|name| !name.is_empty()) else { return Ok(around.clone()) };
        let mut look = (*around.look).clone();
        let style = self.over(&mut look, name)?.or(around.style);
        let below = match style == around.style {
            true => around.below.clone(),
            false => Rc::new(self.chars_of(style).over(&around.paragraph)),
        };
        let props = Rc::new(look.chars.without(&below));
        Ok(Looks { look: Rc::new(look), style, below, props, paragraph: around.paragraph.clone() })
    }

    fn paragraph(
        &mut self,
        xml: &mut Xml<'a, Of>,
        element: &Element<'a, Of>,
        out: &mut Vec<Block>,
        flow: &mut Flow,
    ) -> Result<(), Error> {
        let is_heading = element.name == "h";
        let level = element.get("outline-level").and_then(units::whole).unwrap_or(1).clamp(1, 10) as u8;
        let level = if is_heading { level } else { 0 };
        let style = element.get("style-name").unwrap_or_default();
        let resolved = match self.sheet.style(Family::Paragraph, style) {
            Some(_) => self.resolve(style)?,
            None => {
                let usual = self.sheet.usual_style(level);
                self.resolve(&usual)?
            }
        };
        self.tell_more(&resolved);
        let mut stand = resolved.stand.clone();
        let turned = flow.turn.take();
        if flow.is_on_pages() {
            let is_break = stand.before == Some(Break::Page) || turned == Some(Break::Page);
            let turn = Turn { master: resolved.master.as_deref(), number: stand.page_number, is_break };
            let is_break = self.turn(out, turn)?;
            if is_break != (stand.before == Some(Break::Page)) || is_break {
                stand.is_on_new_page(is_break);
            }
        }
        stand.paras.outline_level = match resolved.paras_below.outline_level {
            None if level == 0 => None,
            _ => Some(level),
        };

        // Its place in a list, and what stands before it.
        let mut label = None;
        let fresh = flow.fresh.take();
        if let Some(at) = flow.at.clone() {
            let name = if at.style.is_empty() { resolved.list.clone() } else { Some(at.style.to_string()) };
            let id = match name.as_deref() {
                // The paragraph's style says that it is in none.
                Some("") => None,
                name => match self.list(name.unwrap_or_default())? {
                    None => Some(self.usual_list()?),
                    known => known,
                },
            };
            if let Some(id) = id {
                if let Some(fresh) =
                    fresh.filter(|_| !element.get("is-list-header").is_some_and(units::is_true))
                {
                    label = self.label(&mut flow.lists, &at, id, fresh);
                }
                let paras = self.level_paras(&at, id).cloned().unwrap_or_default();
                // Only a line with a label hangs out.
                let first = if label.is_some() {
                    paras.first_line
                } else {
                    paras.first_line.map(|_| Default::default())
                };
                let left = paras.left.filter(|_| !resolved.has_indents[0]);
                let first = first.filter(|_| !resolved.has_indents[1]);
                stand.indent(left, first, &resolved.look, self.has_loose_tabs);
                if let Some(tabs) = paras.tabs.filter(|_| label.is_some() && !resolved.has_indents[0]) {
                    let mut all = stand.paras.tabs.take().unwrap_or_default();
                    all.extend(tabs);
                    all.sort_by_key(|tab| tab.position);
                    all.dedup_by_key(|tab| tab.position);
                    stand.paras.tabs = Some(all);
                }
            }
        } else if is_heading
            && let Some((of, at)) =
                self.heading_label(&mut flow.lists, element, usize::from(level) - 1, &resolved)?
        {
            let id = of.item.map(|item| item.list);
            if let Some(paras) = id.and_then(|id| self.level_paras(&at, id)).cloned() {
                let left = paras.left.filter(|_| !resolved.has_indents[0]);
                let first = paras.first_line.filter(|_| !resolved.has_indents[1]);
                stand.indent(left, first, &resolved.look, self.has_loose_tabs);
            }
            label = Some(of);
        }

        let tabs = stand.paras.tabs.as_ref().map_or(0, |tabs| tabs.len() * 32);
        self.budget.memory(size_of::<Block>() + tabs)?;
        let mut looks = self.looks(&resolved);
        if flow.is_hidden {
            let mut look = (*looks.look).clone();
            look.chars.hidden = Some(true);
            looks.props = Rc::new(look.chars.without(&looks.below));
            looks.look = Rc::new(look);
        }
        // LibreOffice says apart what the mark at the end looks like.
        let marker = element.get_in(Of::LibreOffice, "marker-style-name");
        let mark = self.looks_in(&looks, marker)?;
        let mark = mark.look.chars.without(&resolved.chars_below);
        if let Some(label) = &mut label {
            self.show(&flow.lists, label, &mark, resolved.look.chars.language.as_deref())?;
        }
        let mut paragraph = Paragraph {
            style: resolved.id,
            props: stand.paras.without(&resolved.paras_below),
            label,
            inlines: Vec::new(),
            mark,
            own: Vec::new(),
        };
        // No page begins twice.
        if paragraph.props.page_break_before == Some(false)
            && resolved.paras_below.page_break_before.is_none()
        {
            paragraph.props.page_break_before = None;
        }
        let mut line = Line::new();
        if flow.is_on_pages() && (stand.before == Some(Break::Column) || turned == Some(Break::Column)) {
            line.put(InlineKind::Break(Break::Column), &looks);
            line.space = Space::IsThere;
        }
        self.inlines(xml, &mut line, &looks, flow)?;
        // A paragraph without letters is as high as those would be that LibreOffice has none of in a span.
        let is_empty = line.inlines.iter().all(|inline| matches!(inline.kind, InlineKind::Bookmark(_)));
        if let Some(look) =
            line.nothing.take().filter(|_| is_empty && marker.is_none() && paragraph.label.is_none())
        {
            paragraph.mark = look.chars.without(&resolved.chars_below);
        }
        self.end_line(line, std::mem::take(&mut paragraph), out)?;
        flow.turn = stand.after;
        Ok(())
    }

    /// Ends a paragraph, and puts it before the text of the frames that were in it.
    fn end_line(
        &mut self,
        mut line: Line,
        mut paragraph: Paragraph,
        out: &mut Vec<Block>,
    ) -> Result<(), Error> {
        // A line end after the last word is the file's, and not the text's. One space there may be.
        if line.space == Space::IsThere
            && line.has_line_end
            && let Some(Inline { kind: InlineKind::Text(text), .. }) = line.inlines.last_mut()
            && text.ends_with(' ')
        {
            text.pop();
            if text.is_empty() {
                line.inlines.pop();
            }
        }
        paragraph.inlines = line.inlines;
        out.push(Block::Paragraph(paragraph));
        self.paragraph += 1;
        out.append(&mut line.boxes);
        Ok(())
    }

    /// What is in a paragraph, or in a part of it, until its end.
    pub(super) fn inlines(
        &mut self,
        xml: &mut Xml<'a, Of>,
        line: &mut Line,
        looks: &Looks,
        flow: &mut Flow,
    ) -> Result<(), Error> {
        self.enter()?;
        while let Some(event) = xml.next() {
            match event {
                Event::Text(text) => self.text(&text, line, looks)?,
                Event::Start(element) => self.inline(xml, &element, line, looks, flow)?,
                Event::End => break,
            }
        }
        self.leave();
        Ok(())
    }

    /// Text as it stands in the file, where only the first of some spaces is one.
    fn text(&mut self, text: &str, line: &mut Line, looks: &Looks) -> Result<(), Error> {
        self.budget.work(text.len())?;
        let mut out = String::with_capacity(text.len());
        for c in text.chars() {
            if matches!(c, ' ' | '\t' | '\r' | '\n') {
                if line.space == Space::Counts {
                    out.push(' ');
                    line.space = Space::IsThere;
                    line.has_line_end = false;
                }
                line.has_line_end |= c == '\n';
            } else {
                out.push(c);
                line.space = Space::Counts;
            }
        }
        self.letters(out, line, looks)
    }

    /// Letters, in pieces that look the same.
    fn letters(&mut self, mut text: String, line: &mut Line, looks: &Looks) -> Result<(), Error> {
        if text.contains(char::is_control) {
            text.retain(|c| !c.is_control());
            self.lose(What::Character, How::Dropped);
        }
        if text.is_empty() {
            return Ok(());
        }
        if looks.look.has_more() {
            self.lose(What::CharacterFormat, How::Dropped);
        }
        self.budget.memory(text.len())?;
        let mut rest = &text[..];
        while !rest.is_empty() {
            let (end, script) = first_script(rest, line.script);
            let (piece, after) = rest.split_at(end);
            rest = after;
            line.script = script;
            let own;
            let props = match script {
                Script::Western => &*looks.props,
                _ => {
                    own = looks.look.of(script).without(&looks.below);
                    &own
                }
            };
            if let Some(Inline { style, props: last, kind: InlineKind::Text(before), .. }) =
                line.inlines.last_mut()
                && (*style, &*last) == (looks.style, props)
            {
                before.push_str(piece);
                continue;
            }
            self.budget.memory(size_of::<Inline>())?;
            let kind = InlineKind::Text(piece.to_owned());
            line.inlines.push(Inline { style: looks.style, props: props.clone(), kind, own: Vec::new() });
        }
        Ok(())
    }

    fn inline(
        &mut self,
        xml: &mut Xml<'a, Of>,
        element: &Element<'a, Of>,
        line: &mut Line,
        looks: &Looks,
        flow: &mut Flow,
    ) -> Result<(), Error> {
        self.budget.work(10)?;
        self.budget.memory(size_of::<Inline>())?;
        if element.of != Of::Text {
            return self.other_inline(xml, element, line, looks, flow);
        }
        match element.name {
            "s" => {
                let count = element.get("c").and_then(units::whole).unwrap_or(1) as usize;
                xml.skip();
                self.budget.memory(count)?;
                self.letters(" ".repeat(count), line, looks)?;
                line.space = Space::Counts;
            }
            "tab" => {
                xml.skip();
                line.put(InlineKind::Tab, looks);
            }
            "line-break" => {
                xml.skip();
                line.put(InlineKind::LineBreak, looks);
            }
            "span" => {
                let looks = self.looks_in(looks, element.get("style-name"))?;
                let count = line.inlines.len();
                self.inlines(xml, line, &looks, flow)?;
                if line.inlines.len() == count {
                    line.nothing = Some(looks.look);
                }
            }
            "a" => self.link(xml, element, line, looks, flow)?,
            "note" => self.note(xml, element, line, looks, flow)?,
            // The text itself; what stands above it is left out.
            "ruby" | "ruby-base" | "meta" => self.inlines(xml, line, looks, flow)?,
            "ruby-text" => {
                if !xml.text().is_empty() {
                    self.lose(What::Character, How::Dropped);
                }
            }
            "bookmark" | "reference-mark" => {
                xml.skip();
                self.bookmark(element, line, true, true)?;
            }
            "bookmark-start" | "reference-mark-start" => {
                xml.skip();
                self.bookmark(element, line, true, false)?;
            }
            "bookmark-end" | "reference-mark-end" => {
                xml.skip();
                self.bookmark(element, line, false, true)?;
            }
            name if is_mark(name) => {
                xml.skip();
                if name.contains("-mark") {
                    self.lose(What::Field, How::Dropped);
                }
            }
            "hidden-paragraph" => xml.skip(),
            _ => self.field(xml, element, line, looks)?,
        }
        Ok(())
    }

    fn other_inline(
        &mut self,
        xml: &mut Xml<'a, Of>,
        element: &Element<'a, Of>,
        line: &mut Line,
        looks: &Looks,
        flow: &mut Flow,
    ) -> Result<(), Error> {
        match (element.of, element.name) {
            (Of::Office, "annotation" | "annotation-end") => self.comment(xml, element),
            (Of::Draw, _) => {
                line.space = Space::Counts;
                self.drawing(xml, element, line, looks, flow)?;
            }
            (Of::Office | Of::Style | Of::Svg, _) => xml.skip(),
            _ => {
                // What another program put around some text.
                self.lose(What::Unknown, How::Dropped);
                self.inlines(xml, line, looks, flow)?;
            }
        }
        Ok(())
    }

    fn comment(&mut self, xml: &mut Xml<'a, Of>, element: &Element<Of>) {
        xml.skip();
        if element.name == "annotation" {
            self.lose(What::Comment, How::Dropped);
        }
    }

    fn bookmark(
        &mut self,
        said: &Element<Of>,
        line: &mut Line,
        starts: bool,
        ends: bool,
    ) -> Result<(), Error> {
        let Some(name) = said.get("name").filter(|name| !name.is_empty()) else { return Ok(()) };
        self.budget.memory(name.len())?;
        let name: Arc<str> = name.into();
        // It shows nothing, so a space before it is one before what comes after it.
        if starts {
            line.inlines.push(Inline::new(InlineKind::Bookmark(Bookmark::Start(name.clone()))));
        }
        if ends {
            line.inlines.push(Inline::new(InlineKind::Bookmark(Bookmark::End(name))));
        }
        Ok(())
    }

    fn link(
        &mut self,
        xml: &mut Xml<'a, Of>,
        element: &Element<'a, Of>,
        line: &mut Line,
        looks: &Looks,
        flow: &mut Flow,
    ) -> Result<(), Error> {
        let address = element.get_in(Of::Xlink, "href").unwrap_or_default().to_owned();
        let looks = self.looks_in(looks, element.get("style-name"))?;
        let before = std::mem::take(&mut line.inlines);
        self.inlines(xml, line, &looks, flow)?;
        let result = std::mem::replace(&mut line.inlines, before);
        self.budget.memory(address.len())?;
        if address.is_empty() {
            line.inlines.extend(result);
        } else {
            // It looks as its text does.
            let (style, props) = match result.iter().find(|one| !matches!(one.kind, InlineKind::Bookmark(_)))
            {
                Some(first) => (first.style, first.props.clone()),
                None => (looks.style, (*looks.props).clone()),
            };
            let kind = InlineKind::Field(Field { kind: FieldKind::Link(address), result });
            line.inlines.push(Inline { style, props, kind, own: Vec::new() });
        }
        Ok(())
    }

    fn field(
        &mut self,
        xml: &mut Xml<'a, Of>,
        element: &Element<'a, Of>,
        line: &mut Line,
        looks: &Looks,
    ) -> Result<(), Error> {
        let start = xml.place();
        let text = xml.text().replace(['\n', '\r', '\t'], " ");
        self.budget.work(xml.place() - start)?;
        self.budget.memory(text.len())?;
        line.space = Space::Counts;
        let is_fixed = element.get("fixed").is_some_and(units::is_true);
        let kind = match element.name {
            // Text that was a field once.
            _ if is_fixed => None,
            "hidden-text" | "conditional-text" | "placeholder" | "script" => None,
            "page-number" if element.get("select-page").unwrap_or("current") == "current" => {
                match element.get_in(Of::Style, "num-format").and_then(number_kind) {
                    None => Some(FieldKind::PageNumber),
                    Some(kind) => Some(field::page_number(kind)),
                }
            }
            "page-count" => Some(FieldKind::PageCount),
            "date" => Some(FieldKind::Date),
            "time" => Some(FieldKind::Time),
            name => field::word(name, |name| element.get(name)).map(FieldKind::Word),
        };
        if element.get_in(Of::Style, "data-style-name").is_some() && !is_fixed {
            // How it writes a date is that of the program from now on.
            self.lose(What::Field, How::Approximated);
        }
        let Some(kind) = kind else {
            if !is_fixed {
                self.lose(What::Field, How::Replaced);
            }
            return self.letters(text, line, looks);
        };
        let mut inner = Line::new();
        self.letters(text, &mut inner, looks)?;
        line.put(InlineKind::Field(Field { kind, result: inner.inlines }), looks);
        Ok(())
    }

    fn note(
        &mut self,
        xml: &mut Xml<'a, Of>,
        element: &Element<'a, Of>,
        line: &mut Line,
        looks: &Looks,
        flow: &mut Flow,
    ) -> Result<(), Error> {
        self.enter()?;
        let kind =
            if element.get("note-class") == Some("endnote") { NoteKind::Endnote } else { NoteKind::Footnote };
        let id = NoteId(self.document.notes.len() as u32);
        self.budget.memory(size_of::<Note>())?;
        self.document.notes.push(Note { kind, ..Note::default() });
        let of_kind = self.note_styles[kind as usize].clone();
        let anchor = self.looks_in(looks, of_kind.in_text.as_deref())?;
        line.put(InlineKind::Note(id), &anchor);
        let (mut mark, mut blocks) = (None, Vec::new());
        while let Some(event) = xml.next() {
            match event {
                Event::Start(element) if element.is(Of::Text, "note-citation") => {
                    let own = element.get("label").filter(|label| !label.is_empty()).map(str::to_owned);
                    let shown = xml.text();
                    if own.is_none() {
                        self.first_citation(kind, shown);
                    }
                    mark = own;
                }
                Event::Start(element) if element.is(Of::Text, "note-body") => {
                    let mut inner = Flow::new(Where::Note);
                    inner.is_hidden = flow.is_hidden;
                    self.blocks(xml, &mut blocks, &mut inner)?;
                }
                Event::Start(_) => xml.skip(),
                Event::End => break,
                Event::Text(_) => {}
            }
        }
        if blocks.is_empty() {
            blocks.push(Block::Paragraph(Paragraph::default()));
        }
        // The number is before the text without a word.
        if let Some(Block::Paragraph(first)) = blocks.first_mut() {
            let resolved = self.resolved_of(first.style);
            let plain = self.looks(&resolved);
            let number = self.looks_in(&plain, of_kind.in_note.as_deref())?;
            first.inlines.insert(0, number.inline(InlineKind::NoteNumber));
        }
        let mark = mark.map(|mark| mark.chars().filter(|c| !c.is_control()).collect::<String>().into());
        self.document.notes[id.0 as usize] = Note { kind, mark, blocks };
        self.leave();
        Ok(())
    }

    /// What a style that the document has comes to.
    fn resolved_of(&self, id: Option<StyleId>) -> Resolved {
        let (look, stand) = match id.and_then(|id| self.sheet.look_of(id)) {
            Some((look, stand)) => (look.clone(), stand.clone()),
            None => (self.default_look.clone(), self.default_stand.clone()),
        };
        let (chars_below, paras_below) = (look.chars.clone(), stand.paras.clone());
        Resolved { id, look, stand, chars_below, paras_below, ..Resolved::default() }
    }

    /// The names of styles that a frame or something like it says.
    pub(super) fn graphic<T>(
        &self,
        name: Option<&str>,
        get: impl Fn(&docmeleon_packing::xml::Node<'a, Of>) -> Option<T>,
    ) -> Option<T> {
        self.sheet.find(Family::Graphic, name, get)
    }
}

fn is_index(name: &str) -> bool {
    matches!(
        name,
        "table-of-content"
            | "illustration-index"
            | "table-index"
            | "object-index"
            | "user-index"
            | "alphabetical-index"
            | "bibliography"
    )
}
