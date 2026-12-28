//! The walk through a text: the main one, a header, a footer or a note, with the tables, text boxes and fields in it.

use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;

use docmeleon_core::{Error, How, Length, What};
use docmeleon_text::{
    Alignment, Block, Bookmark, Break, Field, FieldKind, Formula, Inline, InlineKind, Note, NoteId, NoteKind,
    Row, Symbol, Table,
};
use docmeleon_word::read::chars::Script;
use docmeleon_word::read::styles::Look;

use super::Reader;
use super::drawing::{Drawing, Place};
use super::events::Events;
use super::lists::Counts;
use super::package::Text;
use super::paragraphs::{Build, Run};
use super::tables::{self, Planned};
use crate::names::{Element, Event, Node, Of, has, is_on, val};

/// What an element's end means.
enum End {
    Nothing,
    Paragraph,
    Table,
    Row,
    Cell,
    Run,
    /// A field or a link in one element.
    Field,
    Box,
    /// A drawing, and the one around it.
    Drawing(Box<Drawing>),
    /// Things that are drawn together, and the scale of what is around them.
    Group([(i64, i64); 2]),
    /// What Japanese has above a word stands behind it.
    Ruby,
}

/// A text that paragraphs come after each other in: all of it, a cell or a text box.
#[derive(Debug, Default)]
pub(super) struct Story<'p> {
    pub(super) blocks: Vec<Block>,
    /// The paragraph that is being read.
    pub(super) build: Option<Build<'p>>,
    /// What stood in paragraphs whose mark is gone, for the next one.
    pub(super) carried: Vec<Inline>,
    /// Ends of places with names between paragraphs.
    pub(super) marks: Vec<Inline>,
    /// The text boxes that hang on the paragraph.
    pub(super) boxes: Vec<Block>,
    fields: Vec<Frame>,
    table: Option<OpenTable>,
    /// What a table says of the text.
    pub(super) look: Rc<Look>,
    pub(super) width: Length,
}

/// A table whose end has not come.
#[derive(Debug)]
struct OpenTable {
    planned: std::vec::IntoIter<Planned>,
    rows: Vec<Row>,
    row: Planned,
    /// How many cells of the row have begun.
    cells: usize,
}

/// A field whose end has not come.
#[derive(Debug, Default)]
struct Frame {
    instruction: String,
    /// Where it leads, for a link that is an element.
    link: Option<String>,
    /// What follows is its result.
    shows: bool,
    result: Vec<Inline>,
    /// It goes on beyond a paragraph.
    is_spread: bool,
    /// Whether the box of a form is checked.
    is_checked: Option<bool>,
}

impl Frame {
    /// What it shows; none if there is no such thing.
    fn kind(&self) -> Option<FieldKind> {
        match &self.link {
            Some(to) => Some(FieldKind::Link(to.clone())),
            None if self.instruction.trim().is_empty() => None,
            None => Some(FieldKind::of_word(&self.instruction)),
        }
    }
}

/// Where the walk is, in one text.
#[derive(Debug)]
pub(super) struct At<'p> {
    part: &'p Text,
    pub(super) is_main: bool,
    /// All of the text, and the cells and text boxes that it is in now.
    pub(super) stories: Vec<Story<'p>>,
    pub(super) run: Run,
    pub(super) counts: Counts,
    /// The places with names that have started, by their numbers in the file.
    places: HashMap<String, Arc<str>>,
    drawing: Drawing,
    ruby: Option<String>,
    /// The note whose own mark the text is.
    marked: Option<NoteId>,
}

impl<'p> At<'p> {
    pub(super) fn new(part: &'p Text, width: Length, is_main: bool) -> At<'p> {
        At {
            part,
            is_main,
            stories: vec![Story { width, ..Story::default() }],
            run: Run::default(),
            counts: Counts::default(),
            places: HashMap::new(),
            drawing: Drawing::default(),
            ruby: None,
            marked: None,
        }
    }
}

/// The last paragraph of a text, also if that is in a table.
fn last_inlines(blocks: &mut [Block]) -> Option<&mut Vec<Inline>> {
    match blocks.last_mut()? {
        Block::Paragraph(p) => Some(&mut p.inlines),
        Block::Table(table) => last_inlines(&mut table.rows.last_mut()?.cells.last_mut()?.blocks),
    }
}

impl<'p> Reader<'p> {
    /// Reads a text up to the end of the element that the XML is in, or all of it.
    pub(super) fn walk(
        &mut self,
        xml: &mut Events<'p>,
        part: &'p Text,
        width: Length,
        is_main: bool,
    ) -> Result<Vec<Block>, Error> {
        let around = std::mem::replace(&mut self.at, At::new(part, width, is_main));
        let mut ends: Vec<End> = Vec::new();
        let mut place = xml.place();
        while let Some(event) = xml.next() {
            self.budget.work(1 + xml.place().saturating_sub(place))?;
            place = xml.place();
            match event {
                Event::Text(_) => {}
                Event::End => match ends.pop() {
                    Some(end) => self.end(end)?,
                    None => break,
                },
                Event::Start(e) => {
                    let end = self.start(xml, e)?;
                    ends.extend(end);
                }
            }
        }
        let mut blocks = self.end_story()?;
        // A place whose end is missing ends with the text.
        let open = std::mem::take(&mut self.at.places);
        let ends = open.into_values().map(|name| Inline::new(InlineKind::Bookmark(Bookmark::End(name))));
        if let Some(last) = last_inlines(&mut blocks) {
            last.extend(ends);
        }
        self.at = around;
        Ok(blocks)
    }

    /// The text that is being read.
    pub(super) fn story(&mut self) -> &mut Story<'p> {
        if self.at.stories.is_empty() {
            self.at.stories.push(Story::default());
        }
        let last = self.at.stories.len() - 1;
        &mut self.at.stories[last]
    }

    fn begin_story(&mut self, look: Rc<Look>, width: Length) -> Result<(), Error> {
        self.budget.depth(self.at.stories.len())?;
        self.budget.memory(size_of::<Story>())?;
        self.at.stories.push(Story { look, width, ..Story::default() });
        Ok(())
    }

    /// Ends a text, a cell or a text box, and gives what is in it.
    fn end_story(&mut self) -> Result<Vec<Block>, Error> {
        self.end_paragraph()?;
        if !self.story().carried.is_empty() || !self.story().boxes.is_empty() {
            self.begin_paragraph()?;
            self.end_paragraph()?;
        }
        // The text in the instruction of a field without an end shows nowhere.
        if self.story().fields.iter().any(|field| !field.shows && !field.instruction.trim().is_empty()) {
            self.lose(What::Field, How::Dropped);
        }
        let mut story = self.at.stories.pop().unwrap_or_default();
        let mut marks = std::mem::take(&mut story.marks);
        if let Some(last) = last_inlines(&mut story.blocks) {
            last.append(&mut marks);
        }
        Ok(story.blocks)
    }

    /// Reads the start of an element and gives what its end means; none if it has been read to its end.
    fn start(&mut self, xml: &mut Events<'p>, e: Element<'p>) -> Result<Option<End>, Error> {
        match e.of {
            Of::Word => self.word(xml, e),
            Of::Math if matches!(e.name, "oMath" | "oMathPara") => {
                self.formula(xml)?;
                Ok(None)
            }
            Of::Math => Ok(Some(End::Nothing)),
            _ => self.drawing(xml, e),
        }
    }

    fn word(&mut self, xml: &mut Events<'p>, e: Element<'p>) -> Result<Option<End>, Error> {
        match e.name {
            "p" => {
                self.begin_paragraph()?;
                return Ok(Some(End::Paragraph));
            }
            "tbl" => {
                self.begin_table(xml)?;
                return Ok(Some(End::Table));
            }
            "tr" => {
                let Some(table) = &mut self.story().table else { return Ok(Some(End::Nothing)) };
                (table.row, table.cells) = (table.planned.next().unwrap_or_default(), 0);
                if table.row.is_gone {
                    self.lose(What::Revision, How::Dropped);
                    xml.skip();
                    return Ok(None);
                }
                return Ok(Some(End::Row));
            }
            "tc" => {
                let Some(table) = &mut self.story().table else { return Ok(Some(End::Nothing)) };
                let look = table.row.looks.get(table.cells).cloned().unwrap_or_default();
                let width = table.row.row.cells.get(table.cells).map_or(Length::ZERO, |cell| {
                    cell.width - table.row.row.padding.left - table.row.row.padding.right
                });
                table.cells += 1;
                self.begin_story(look, width.max(Length::points(18)))?;
                return Ok(Some(End::Cell));
            }
            "r" => {
                self.at.run = Run::default();
                return Ok(Some(End::Run));
            }
            "pPr" => {
                let node = xml.node(e);
                if self.story().build.is_some() {
                    self.paragraph_props(Some(&node))?;
                }
                return Ok(None);
            }
            "rPr" => {
                let node = xml.node(e);
                self.run_props(&node);
                return Ok(None);
            }
            "t" => {
                let is_kept = e.get_in(Of::Xml, "space") == Some("preserve");
                let text = xml.text();
                // Without the word, spaces at the ends are only the file's looks.
                let text = if is_kept { &text } else { text.trim_matches([' ', '\t', '\r', '\n']) };
                self.put_text(text)?;
                return Ok(None);
            }
            "instrText" => {
                let text = xml.text();
                self.budget.memory(text.len())?;
                if let Some(field) = self.story().fields.last_mut().filter(|field| !field.shows) {
                    field.instruction.push_str(&text);
                }
                return Ok(None);
            }
            "fldChar" => {
                let node = xml.node(e);
                match node.get("fldCharType") {
                    Some("begin") => {
                        self.begin_field(Frame { is_checked: is_checked(&node), ..Frame::default() })?;
                    }
                    Some("separate") => {
                        if let Some(field) = self.story().fields.last_mut() {
                            field.shows = true;
                        }
                    }
                    Some("end") => self.end_field()?,
                    _ => {}
                }
                return Ok(None);
            }
            "fldSimple" => {
                let instruction = e.get("instr").unwrap_or_default().to_owned();
                self.budget.memory(instruction.len())?;
                self.begin_field(Frame { instruction, shows: true, ..Frame::default() })?;
                return Ok(Some(End::Field));
            }
            "hyperlink" => {
                let mut to = e.get_in(Of::Relation, "id").and_then(|id| self.at.part.outside(id));
                to = to.filter(|to| !to.trim().is_empty());
                let anchor = e.get("anchor").filter(|name| !name.trim().is_empty());
                let anchor = anchor.map(|name| format!("#{name}")).unwrap_or_default();
                let to = to.unwrap_or_default().to_owned() + &anchor;
                self.budget.memory(to.len())?;
                self.begin_field(Frame { link: Some(to), shows: true, ..Frame::default() })?;
                return Ok(Some(End::Field));
            }
            // Text that a tracked change took out, or took elsewhere, where it stands too.
            "del" | "moveFrom" => {
                self.lose(What::Revision, How::Dropped);
                xml.skip();
                return Ok(None);
            }
            "ins" | "moveTo" => self.lose(What::Revision, How::Dropped),
            "sectPr" => {
                let node = xml.node(e);
                if self.at.is_main && self.at.stories.len() == 1 {
                    self.last_section = Some(node);
                }
                return Ok(None);
            }
            // What is no text.
            "sdtPr" | "sdtEndPr" | "background" | "rubyPr" | "tblPr" | "tblGrid" | "trPr" | "tcPr"
            | "tblPrEx" | "smartTagPr" | "customXmlPr" | "delText" | "delInstrText" => {
                xml.skip();
                return Ok(None);
            }
            "ruby" => return Ok(Some(End::Ruby)),
            "rt" => {
                self.at.ruby = Some(xml.text()).filter(|text| !text.trim().is_empty());
                return Ok(None);
            }
            "txbxContent" => {
                let width = self.story().width;
                self.begin_story(Rc::default(), width)?;
                return Ok(Some(End::Box));
            }
            "drawing" | "pict" | "object" => {
                let around = Box::new(std::mem::take(&mut self.at.drawing));
                if e.name == "object" {
                    self.lose(What::Object, How::Approximated);
                }
                return Ok(Some(End::Drawing(around)));
            }
            "tab" => self.put(InlineKind::Tab)?,
            // One that says itself where it goes to.
            "ptab" => {
                self.lose(What::ParagraphFormat, How::Approximated);
                self.put(InlineKind::Tab)?;
            }
            "noBreakHyphen" => self.put_text("\u{2011}")?,
            "softHyphen" => self.put_text("\u{ad}")?,
            "cr" => self.put(InlineKind::LineBreak)?,
            "br" => self.put(match e.get("type") {
                Some("page") => InlineKind::Break(Break::Page),
                Some("column") => InlineKind::Break(Break::Column),
                _ => InlineKind::LineBreak,
            })?,
            "sym" => {
                let code = e.get("char").and_then(|n| u32::from_str_radix(n.trim(), 16).ok());
                let font = e.get("font").filter(|name| !name.trim().is_empty());
                self.put_sign(code.unwrap_or(0), font, None)?;
            }
            "pgNum" => {
                let field = Field { kind: FieldKind::PageNumber, result: Vec::new() };
                self.put(InlineKind::Field(field))?;
            }
            "footnoteReference" => self.note(NoteKind::Footnote, &e)?,
            "endnoteReference" => self.note(NoteKind::Endnote, &e)?,
            "footnoteRef" | "endnoteRef" => self.put(InlineKind::NoteNumber)?,
            "commentReference" => self.lose(What::Comment, How::Dropped),
            "bookmarkStart" => {
                let name = e.get("name").filter(|name| !matches!(*name, "" | "_GoBack"));
                if let (Some(id), Some(name)) = (e.get("id"), name) {
                    self.budget.memory(2 * (id.len() + name.len()) + size_of::<Inline>() + 64)?;
                    let name: Arc<str> = name.into();
                    self.mark(Bookmark::Start(name.clone()));
                    if let Some(open) = self.at.places.insert(id.to_owned(), name) {
                        self.mark(Bookmark::End(open));
                    }
                }
            }
            "bookmarkEnd" => {
                if let Some(name) = e.get("id").and_then(|id| self.at.places.remove(id)) {
                    self.budget.memory(size_of::<Inline>())?;
                    self.mark(Bookmark::End(name));
                }
            }
            "altChunk" | "subDoc" => self.lose(What::Object, How::Dropped),
            _ => {}
        }
        Ok(Some(End::Nothing))
    }

    /// What is not Word's own vocabulary: mostly drawings, in the forms of today and of before 2010.
    fn drawing(&mut self, xml: &mut Events<'p>, e: Element<'p>) -> Result<Option<End>, Error> {
        let scale = self.at.drawing.scale();
        self.at.drawing.take(&e);
        match (e.of, e.name) {
            (Of::Picture, "pic") => {
                let node = xml.node(e);
                self.picture(self.at.drawing.picture(&node, self.at.part))?;
                return Ok(None);
            }
            // What a shape is filled with.
            (Of::Drawing, "blip") => self.picture(self.at.drawing.blip(&e, self.at.part))?,
            (Of::Vml, "imagedata") => self.picture(self.at.drawing.old(&e, self.at.part))?,
            (Of::Group, "wgp" | "grpSp") | (Of::Vml, "group") => return Ok(Some(End::Group(scale))),
            (Of::Group, "grpSpPr") => {
                let node = xml.node(e);
                self.at.drawing.group(&node);
                return Ok(None);
            }
            // What shapes have in common, and settings of objects, some of which are texts.
            (Of::Vml, "shapetype") | (Of::Office, _) => {
                xml.skip();
                return Ok(None);
            }
            _ => {}
        }
        Ok(Some(End::Nothing))
    }

    fn picture(&mut self, place: Place) -> Result<(), Error> {
        self.at.drawing.found += 1;
        if place.is_turned || self.at.drawing.floats {
            self.lose(What::Picture, How::Approximated);
        }
        let pictures = &mut self.document.pictures;
        match self.pictures.place(place, self.package, pictures, &mut self.budget)? {
            Some(mut placed) => {
                placed.description = self.at.drawing.description.clone();
                self.put(InlineKind::Picture(placed))
            }
            None => {
                self.lose(What::Picture, How::Dropped);
                Ok(())
            }
        }
    }

    fn end(&mut self, end: End) -> Result<(), Error> {
        match end {
            End::Nothing => {}
            End::Paragraph => self.end_paragraph()?,
            End::Table => self.end_table(),
            End::Row => self.end_row(),
            End::Cell => {
                let blocks = self.end_story()?;
                if let Some(table) = &mut self.story().table
                    && let Some(cell) = table.row.row.cells.get_mut(table.cells.saturating_sub(1))
                {
                    cell.blocks = blocks;
                }
            }
            End::Run => {
                self.at.run = Run::default();
                if let Some(id) = self.at.marked.take() {
                    begin_with_mark(&mut self.document.notes[id.0 as usize]);
                }
            }
            End::Field => self.end_field()?,
            End::Box => {
                let mut blocks = self.end_story()?;
                self.at.drawing.found += 1;
                self.lose(What::Object, How::Approximated);
                self.story().boxes.append(&mut blocks);
                self.at.run = Run::default();
            }
            End::Drawing(around) => {
                if self.at.drawing.found == 0 {
                    self.lose(What::Object, How::Dropped);
                }
                self.at.drawing = *around;
            }
            End::Group(scale) => self.at.drawing.end_group(scale),
            End::Ruby => {
                if let Some(ruby) = self.at.ruby.take() {
                    self.lose(What::Character, How::Approximated);
                    self.put_text(&format!("({})", ruby.trim()))?;
                }
            }
        }
        Ok(())
    }

    // Tables.

    fn begin_table(&mut self, xml: &Events<'p>) -> Result<(), Error> {
        self.end_paragraph()?;
        if !self.story().carried.is_empty() {
            self.begin_paragraph()?;
            self.end_paragraph()?;
        }
        let width = self.story().width;
        let styles = &mut self.sheet.tables;
        let planned =
            tables::plan(xml.clone(), styles, width, self.has_tables_out, &mut self.lost, &mut self.budget)?;
        self.tell();
        self.end_table();
        self.story().table = Some(OpenTable {
            planned: planned.into_iter(),
            rows: Vec::new(),
            row: Planned::default(),
            cells: 0,
        });
        Ok(())
    }

    fn end_row(&mut self) {
        let Some(table) = &mut self.story().table else { return };
        let Planned { mut row, goes_across, is_backward, .. } = std::mem::take(&mut table.row);
        if goes_across.contains(&true) {
            for (cell, goes_across) in std::mem::take(&mut row.cells).into_iter().zip(goes_across) {
                match row.cells.last_mut().filter(|_| goes_across) {
                    Some(first) => {
                        first.width = first.width + cell.width;
                        first.borders.right = cell.borders.right;
                        let shows = |block: &Block| match block {
                            Block::Paragraph(p) => !p.is_empty(),
                            Block::Table(_) => true,
                        };
                        if cell.blocks.iter().any(shows) {
                            first.blocks.extend(cell.blocks);
                        }
                    }
                    None => row.cells.push(cell),
                }
            }
        }
        if is_backward {
            row.cells.reverse();
            for cell in &mut row.cells {
                std::mem::swap(&mut cell.borders.left, &mut cell.borders.right);
            }
            row.alignment = match row.alignment {
                Alignment::Left => Alignment::Right,
                Alignment::Right => Alignment::Left,
                other => other,
            };
        }
        if !row.cells.is_empty() {
            table.rows.push(row);
        }
    }

    fn end_table(&mut self) {
        let story = self.story();
        if let Some(table) = story.table.take().filter(|table| !table.rows.is_empty()) {
            story.blocks.push(Block::Table(Table { rows: table.rows }));
        }
    }

    // Notes and places with names.

    fn note(&mut self, kind: NoteKind, e: &Element) -> Result<(), Error> {
        let note = e.get("id").and_then(|id| self.notes.get(&(kind, id.to_owned()))).cloned();
        let Some(mut xml) = note.filter(|_| self.at.is_main) else {
            self.lose(What::Note, How::Dropped);
            return Ok(());
        };
        self.budget.memory(size_of::<Note>())?;
        let id = NoteId(self.document.notes.len() as u32);
        self.document.notes.push(Note { kind, ..Note::default() });
        self.put(InlineKind::Note(id))?;
        if has(e, "customMarkFollows") {
            self.at.marked = Some(id);
        }
        let part = match kind {
            NoteKind::Footnote => &self.package.footnotes,
            NoteKind::Endnote => &self.package.endnotes,
        };
        let width = self.at.stories.first().map_or(Length::ZERO, |story| story.width);
        let blocks = self.walk(&mut xml, part, width, false)?;
        self.document.notes[id.0 as usize].blocks = blocks;
        Ok(())
    }

    /// Takes text that is the mark of a note, in the place of its number. Whether it was that.
    pub(super) fn put_in_mark(&mut self, text: &str) -> Result<bool, Error> {
        let Some(id) = self.at.marked else { return Ok(false) };
        self.budget.memory(text.len() + 32)?;
        let note = &mut self.document.notes[id.0 as usize];
        let before = note.mark.as_deref().unwrap_or_default();
        note.mark = Some((before.to_owned() + text).into());
        Ok(true)
    }

    /// Puts an end of a place with a name where the text is, or before the next paragraph.
    fn mark(&mut self, mark: Bookmark) {
        let inline = Inline::new(InlineKind::Bookmark(mark));
        let story = self.story();
        let field = story.fields.iter_mut().rev().find(|field| field.shows);
        match (&mut story.build, field) {
            (Some(_), Some(field)) => field.result.push(inline),
            (Some(build), None) => build.paragraph.inlines.push(inline),
            (None, _) => story.marks.push(inline),
        }
    }

    /// Puts something in the paragraph, or in the field that is open in it.
    pub(super) fn put_inline(&mut self, inline: Inline) -> Result<(), Error> {
        if self.story().build.is_none() {
            // Text that is in no paragraph.
            let run = std::mem::take(&mut self.at.run);
            self.begin_paragraph()?;
            self.at.run = run;
        }
        let story = self.story();
        let target = match (story.fields.last_mut(), &mut story.build) {
            (Some(field), _) => &mut field.result,
            (None, Some(build)) => &mut build.paragraph.inlines,
            (None, None) => return Ok(()),
        };
        if let InlineKind::Text(text) = &inline.kind
            && let Some(last) = target.last_mut()
            && (last.style, &last.props) == (inline.style, &inline.props)
            && let InlineKind::Text(before) = &mut last.kind
        {
            before.push_str(text);
            let len = text.len();
            return self.budget.memory(len);
        }
        let text = if let InlineKind::Text(text) = &inline.kind { text.len() } else { 0 };
        target.push(inline);
        self.budget.memory(size_of::<Inline>() + text)
    }

    // Fields.

    fn begin_field(&mut self, frame: Frame) -> Result<(), Error> {
        self.budget.memory(size_of::<Frame>())?;
        let depth = self.story().fields.len();
        self.budget.depth(depth)?;
        self.story().fields.push(frame);
        Ok(())
    }

    fn end_field(&mut self) -> Result<(), Error> {
        let Some(mut field) = self.story().fields.pop() else { return Ok(()) };
        if let Some(above) = self.story().fields.last_mut().filter(|above| !above.shows) {
            // One in the instruction of another says what stands there.
            for inline in &field.result {
                if let InlineKind::Text(text) = &inline.kind {
                    above.instruction.push_str(text);
                }
            }
            return Ok(());
        }
        let kind = field.kind();
        let is_link = matches!(&kind, Some(FieldKind::Link(to)) if !to.is_empty());
        if let Some(symbol) = Symbol::of(&field.instruction).filter(|_| field.link.is_none()) {
            let Symbol { code, is_unicode, font, size } = symbol;
            // The codes below 256 are those of Windows in the West, or of the font.
            let c = u8::try_from(code).ok().filter(|_| !is_unicode && font.is_none());
            let code = c.map_or(code, |byte| u32::from(west(byte)));
            return self.put_sign(code, font.as_deref(), size);
        }
        let result = std::mem::take(&mut field.result);
        match kind {
            Some(_) if is_link && result.is_empty() => Ok(()),
            Some(kind) if is_link || !field.is_spread && !matches!(kind, FieldKind::Link(_)) => {
                let (style, props) = match result.first() {
                    Some(first) => (first.style, first.props.clone()),
                    None => (self.at.run.style, self.looks(Script::West)?),
                };
                let mut result = result;
                if let Some(is_checked) = field.is_checked.filter(|_| result.is_empty()) {
                    let sign = if is_checked { "☒" } else { "☐" };
                    result.push(Inline { style, props: props.clone(), ..Inline::text(sign) });
                }
                let kind = InlineKind::Field(Field { kind, result });
                self.put_inline(Inline { style, props, ..Inline::new(kind) })
            }
            kind => {
                // Its result stands in the text without it.
                if kind.is_some_and(|kind| !matches!(kind, FieldKind::Link(_))) {
                    self.lose(What::Field, How::Approximated);
                }
                result.into_iter().try_for_each(|inline| self.put_inline(inline))
            }
        }
    }

    /// Lets what open fields have so far stand in the paragraph that ends. A link is one in each of its paragraphs.
    pub(super) fn break_fields(&mut self) {
        let story = self.story();
        let mut inner: Vec<Inline> = Vec::new();
        for field in story.fields.iter_mut().rev() {
            let mut inlines = std::mem::take(&mut field.result);
            inlines.append(&mut inner);
            field.is_spread |= field.shows || !inlines.is_empty();
            let link = field.kind().filter(|kind| matches!(kind, FieldKind::Link(to) if !to.is_empty()));
            inner = match (link, inlines.first()) {
                (Some(kind), Some(first)) => {
                    let (style, props) = (first.style, first.props.clone());
                    let kind = InlineKind::Field(Field { kind, result: inlines });
                    vec![Inline { style, props, ..Inline::new(kind) }]
                }
                _ => inlines,
            };
        }
        if let Some(build) = &mut story.build {
            build.paragraph.inlines.append(&mut inner);
        }
    }

    // Formulas.

    /// A formula, or a paragraph of them, up to its end: each stands on a line.
    fn formula(&mut self, xml: &mut Events<'p>) -> Result<(), Error> {
        self.lose(What::Object, How::Approximated);
        let depth = xml.depth();
        let mut open: Vec<Formula> = vec![Formula::default()];
        // Which elements are a part of it, for their ends.
        let mut ends: Vec<bool> = Vec::new();
        let mut is_next = false;
        while xml.depth() >= depth
            && let Some(event) = xml.next()
        {
            let e = match event {
                Event::Start(e) => e,
                Event::End => {
                    if ends.pop() == Some(true)
                        && let Some(ended) = open.pop()
                    {
                        self.budget.memory(ended.size())?;
                        self.budget.work(ended.size())?;
                        if let Some(above) = open.last_mut() {
                            above.take(ended);
                        }
                    }
                    continue;
                }
                Event::Text(_) => continue,
            };
            let part = Formula::named(e.name).filter(|_| e.of == Of::Math);
            match (e.of, e.name) {
                (Of::Math, "oMath") => {
                    // The next one of a paragraph of them.
                    let text = open.first_mut().map(|whole| std::mem::take(&mut whole.text));
                    self.put_formula(&text.unwrap_or_default(), &mut is_next)?;
                }
                (Of::Math, "t") => {
                    let is_kept = e.get_in(Of::Xml, "space") == Some("preserve");
                    let text = xml.text();
                    let text = if is_kept { &text } else { text.trim_matches([' ', '\t', '\r', '\n']) };
                    self.budget.memory(text.len())?;
                    if let Some(part) = open.last_mut() {
                        part.text.push_str(text);
                    }
                    continue;
                }
                (Of::Math, "ctrlPr" | "argPr" | "rPr" | "mcs") | (Of::Word, "rPr") => {
                    xml.skip();
                    continue;
                }
                (Of::Word, "del" | "moveFrom") => {
                    self.lose(What::Revision, How::Dropped);
                    if let Some(part) = open.last_mut() {
                        part.has_deleted = true;
                    }
                    xml.skip();
                    continue;
                }
                (Of::Word, "drawing" | "pict" | "object") => {
                    self.lose(What::Object, How::Dropped);
                    xml.skip();
                    continue;
                }
                _ => {}
            }
            if let Some(mut part) = part {
                self.budget.memory(size_of::<Formula>())?;
                if part.is_said() {
                    let is_switch = part.name().ends_with("Hide") || part.name() == "show";
                    part.text = val(&e).unwrap_or(if is_switch { "1" } else { "" }).to_owned();
                }
                open.push(part);
                ends.push(true);
            } else {
                ends.push(false);
            }
        }
        while open.len() > 1
            && let Some(ended) = open.pop()
        {
            if let Some(above) = open.last_mut() {
                above.take(ended);
            }
        }
        let text = open.pop().unwrap_or_default().text;
        self.put_formula(&text, &mut is_next)
    }

    fn put_formula(&mut self, text: &str, is_next: &mut bool) -> Result<(), Error> {
        if text.is_empty() {
            return Ok(());
        }
        self.at.run = Run::default();
        if std::mem::replace(is_next, true) {
            self.put(InlineKind::LineBreak)?;
        }
        self.put_text(text)
    }
}

/// Takes a mark that a note begins with for its number: Word has it there as any text.
fn begin_with_mark(note: &mut Note) {
    let (Some(mark), Some(Block::Paragraph(p))) = (&note.mark, note.blocks.first_mut()) else { return };
    let is_text = |inline: &Inline| !matches!(inline.kind, InlineKind::Bookmark(_));
    let Some(at) = p.inlines.iter().position(is_text) else { return };
    let InlineKind::Text(text) = &p.inlines[at].kind else { return };
    let Some(rest) = text.strip_prefix(&mark[..]).map(str::to_owned) else { return };
    let number = Inline { kind: InlineKind::NoteNumber, ..p.inlines[at].clone() };
    if rest.is_empty() {
        p.inlines[at] = number;
    } else {
        p.inlines[at].kind = InlineKind::Text(rest);
        p.inlines.insert(at, number);
    }
}

/// Whether the box of a form is checked, if it is one.
fn is_checked(node: &Node) -> Option<bool> {
    let checked = node.child("ffData")?.child("checkBox")?;
    let said = |name: &str| checked.child(name).map(|n| is_on(n));
    Some(said("checked").or_else(|| said("default")).unwrap_or(false))
}

/// The letter that a byte is in Windows in the West.
fn west(byte: u8) -> char {
    let byte = [byte];
    let text = docmeleon_packing::charset::decode(1252, &byte);
    text.chars().next().unwrap_or('\u{fffd}')
}
