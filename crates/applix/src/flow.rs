//! The text: letters, paragraphs, tables and fields, in the order of the file.
//!
//! What something is stands behind it: a paragraph ends with its style, a cell with its width. A field has its method first and then
//! what it shows, and both can have fields in them.

use std::mem;
use std::ops::Range;

use docmeleon_core::{Error, How, What};
use docmeleon_text::{
    Alignment, Block, Bookmark, Break, Cell, CharProps, Field, FieldKind, Inline, InlineKind, Note, NoteId,
    NoteKind, Paragraph, Row, RowHeight, Sides, StyleId, Table, VerticalAlign,
};

use crate::fields::Method;
use crate::looks::{Edges, Look, has_signs, mils};
use crate::pages::room;
use crate::read::Reader;
use crate::syntax::{Kind, Statement};

/// No cell is wider.
const WIDEST: i32 = 60_000;

/// Text that is being read.
#[derive(Default)]
struct Flow {
    blocks: Vec<Block>,
    inlines: Vec<Inline>,
    /// The paragraph that is being read; nothing before its first letter.
    paragraph: Option<Open>,
    fields: Vec<OpenField>,
    /// The table's rows that are done, and the one that is not.
    rows: Vec<Row>,
    row: Option<Row>,
    /// Where the blocks of the cell begin: what stands before it is of the text around the table.
    cell: usize,
}

/// What a paragraph says behind its text.
struct Open {
    style: Option<StyleId>,
    of_style: Look,
}

struct OpenField {
    /// Where its statement is in the file.
    statement: usize,
    text: String,
    /// What it is; nothing while the method is being read.
    method: Option<Method>,
    /// Where what it shows begins in the paragraph.
    start: usize,
    /// It goes over the end of a paragraph.
    is_split: bool,
}

impl<'a> Reader<'a> {
    /// Reads the text in these statements.
    pub(crate) fn blocks(&mut self, range: Range<usize>) -> Result<Vec<Block>, Error> {
        let all = self.all;
        let mut flow = Flow::default();
        for at in range.clone() {
            let one = &all[at];
            let is_method = flow.fields.iter().rposition(|field| field.method.is_none());
            if flow.paragraph.is_none() && flow.fields.is_empty()
                || flow.paragraph.is_none() && is_method.is_none()
            {
                self.open_paragraph(&mut flow, at..range.end);
            }
            match one.kind {
                Kind::Text => match is_method {
                    Some(field) => {
                        let text = one.text().unwrap_or_default();
                        self.budget.memory(text.len())?;
                        flow.fields[field].text.push_str(text);
                    }
                    None => self.text(&mut flow, one)?,
                },
                Kind::StartField => {
                    self.budget.memory(size_of::<OpenField>())?;
                    let start = flow.inlines.len();
                    flow.fields.push(OpenField {
                        statement: at,
                        text: String::new(),
                        method: None,
                        start,
                        is_split: false,
                    });
                }
                Kind::FieldValue => {
                    if let Some(field) = flow.fields.last_mut().filter(|field| field.method.is_none()) {
                        field.method = Some(Method::of(&field.text));
                        field.start = flow.inlines.len();
                    }
                }
                Kind::EndField => {
                    if let Some(field) = flow.fields.pop() {
                        // One in the method of another is a part of that text.
                        if !flow.fields.iter().any(|outer| outer.method.is_none()) {
                            self.end_field(&mut flow, field)?;
                        }
                    }
                }
                _ if is_method.is_some() => {}
                Kind::Paragraph => self.end_paragraph(&mut flow, Some(one))?,
                Kind::RowStart => self.start_row(&mut flow, one)?,
                Kind::CellEnd => self.end_cell(&mut flow, one)?,
                Kind::PageBreak => flow.inlines.push(Inline::new(InlineKind::Break(Break::Page))),
                Kind::ColumnBreak => flow.inlines.push(Inline::new(InlineKind::Break(Break::Column))),
                Kind::Marker => self.mark(&mut flow, one.text().unwrap_or_default())?,
                Kind::Picture => self.lose(What::Picture, How::Dropped, one.place),
                Kind::Equation => self.lose(What::Object, How::Dropped, one.place),
                _ => {}
            }
        }
        if !flow.inlines.is_empty() {
            self.end_paragraph(&mut flow, None)?;
        }
        flow.end_table();
        Ok(flow.blocks)
    }

    /// Looks behind the text of a paragraph for its style.
    fn open_paragraph(&mut self, flow: &mut Flow, range: Range<usize>) {
        let mut depth = 0;
        let mut style = None;
        for one in &self.all[range] {
            match one.kind {
                Kind::StartField => depth += 1,
                Kind::FieldValue => depth -= 1,
                Kind::Paragraph if depth <= 0 => {
                    style = one.text().and_then(|name| self.styles.find(name));
                    break;
                }
                Kind::CellEnd | Kind::RowStart if depth <= 0 => break,
                _ => {}
            }
        }
        flow.paragraph = Some(Open { style, of_style: self.styles.look(style) });
    }

    fn text(&mut self, flow: &mut Flow, one: &Statement) -> Result<(), Error> {
        let Some(open) = &flow.paragraph else { return Ok(()) };
        let (chars, told) = open.of_style.text(one, &self.colors);
        let props = chars.without(&open.of_style.chars);
        self.tell(told, one.place);
        let is_of_signs = chars.font.as_deref().is_some_and(has_signs);
        let text = one.text().unwrap_or_default();
        self.budget.memory(size_of::<Inline>() + text.len())?;
        let mut letters = String::new();
        for c in text.chars() {
            let kind = match c {
                '\t' => InlineKind::Tab,
                '\n' => InlineKind::LineBreak,
                c if c.is_control() => {
                    self.lose(What::Character, How::Dropped, one.place);
                    continue;
                }
                '\u{21}'..='\u{ff}' if is_of_signs => {
                    letters.extend(char::from_u32(0xf000 + u32::from(c)));
                    continue;
                }
                c => {
                    letters.push(c);
                    continue;
                }
            };
            self.budget.memory(2 * size_of::<Inline>())?;
            flow.letters(&mut letters, &props);
            flow.inlines.push(Inline { props: props.clone(), ..Inline::new(kind) });
        }
        flow.letters(&mut letters, &props);
        Ok(())
    }

    /// Ends a paragraph. Without a statement for its end it is that of a damaged file, or of a cell.
    fn end_paragraph(&mut self, flow: &mut Flow, end: Option<&Statement>) -> Result<(), Error> {
        self.budget.memory(size_of::<Block>())?;
        for field in &mut flow.fields {
            field.is_split = true;
        }
        // A link goes on in the next paragraph.
        for at in (0..flow.fields.len()).rev() {
            let start = mem::take(&mut flow.fields[at].start);
            if let Some(Method::Link { target, file }) = flow.fields[at].method.clone() {
                let place = self.all[flow.fields[at].statement].place;
                self.link(&mut flow.inlines, start, &target, &file, place);
            }
        }
        let open = flow.paragraph.take();
        let (style, of_style) =
            open.map_or_else(|| (None, Look::default()), |open| (open.style, open.of_style));
        let mut paragraph =
            Paragraph { style, inlines: mem::take(&mut flow.inlines), ..Paragraph::default() };
        if let Some(end) = end {
            let mut look = of_style.clone();
            let told = look.take(end, &self.colors, self.level);
            self.tell(told, end.place);
            if look.is_framed {
                self.lose(What::ParagraphFormat, How::Approximated, end.place);
            }
            paragraph.mark = look.chars.without(&of_style.chars);
            paragraph.props = look.paras.without(&of_style.paras);
        }
        flow.blocks_mut_for_paragraph().push(Block::Paragraph(paragraph));
        Ok(())
    }

    /// Starts a row of a table: of the same one if nothing stands between.
    fn start_row(&mut self, flow: &mut Flow, one: &Statement) -> Result<(), Error> {
        if !flow.inlines.is_empty() {
            self.end_paragraph(flow, None)?;
        }
        flow.end_row();
        flow.paragraph = None;
        let has = |word: &str| one.item(word).is_some();
        let number = |word: &str| one.item(word).and_then(|item| item.number());
        self.budget.memory(size_of::<Row>())?;
        flow.cell = flow.blocks.len();
        flow.row = Some(Row {
            alignment: if has("justifyCenter") {
                Alignment::Center
            } else if has("justifyRight") {
                Alignment::Right
            } else {
                Alignment::Left
            },
            left: mils(number("leftIndent").unwrap_or(0).clamp(-WIDEST, WIDEST)),
            height: match number("height").filter(|height| (1..=WIDEST).contains(height)) {
                Some(height) => RowHeight::AtLeast(mils(height)),
                None => RowHeight::Auto,
            },
            heading: has("heading"),
            ..Row::default()
        });
        Ok(())
    }

    /// Ends a cell, and the row after its last one.
    fn end_cell(&mut self, flow: &mut Flow, one: &Statement) -> Result<(), Error> {
        if !flow.inlines.is_empty() {
            self.end_paragraph(flow, None)?;
        }
        if flow.row.is_none() {
            self.lose(What::Table, How::Approximated, one.place);
            flow.end_table();
            flow.cell = flow.blocks.len().saturating_sub(1);
        }
        let mut edges = Edges::default();
        let mut told = false;
        for item in &one.items {
            edges.take(item, &self.colors, &mut told);
        }
        if told {
            self.lose(What::Table, How::Approximated, one.place);
        }
        self.budget.memory(size_of::<Cell>())?;
        let mut blocks = flow.blocks.split_off(flow.cell.min(flow.blocks.len()));
        if blocks.is_empty() {
            blocks.push(Block::Paragraph(Paragraph::default()));
        }
        let width = one.item("width").and_then(|item| item.number()).unwrap_or(1000);
        let row = flow.row.get_or_insert_with(Row::default);
        let padding = Sides {
            top: room(one, ["tm", "topMargin"]),
            right: room(one, ["rm", "rightMargin"]),
            bottom: room(one, ["bm", "bottomMargin"]),
            left: room(one, ["lm", "leftMargin"]),
        };
        // The document has it for a row: that of its first cell.
        if row.cells.is_empty() {
            row.padding = padding;
        }
        row.cells.push(Cell {
            width: mils(width.clamp(10, WIDEST)),
            borders: edges.sides,
            fill: edges.fill,
            align: if one.item("center").is_some() {
                VerticalAlign::Middle
            } else if one.item("bottom").is_some() {
                VerticalAlign::Bottom
            } else {
                VerticalAlign::Top
            },
            blocks,
            ..Cell::default()
        });
        flow.paragraph = None;
        if one.item("last").is_some() {
            flow.end_row();
        }
        Ok(())
    }

    /// Puts a field in the place of what it shows.
    fn end_field(&mut self, flow: &mut Flow, field: OpenField) -> Result<(), Error> {
        let one = &self.all[field.statement];
        let place = one.place;
        // One without a value ends where it begins.
        let method = field.method.unwrap_or_else(|| Method::of(&field.text));
        let start = field.start.min(flow.inlines.len());
        self.budget.memory(size_of::<Inline>())?;
        match method {
            Method::Plain => {}
            Method::Frozen => self.lose(What::Field, How::Replaced, place),
            Method::Link { target, file } => self.link(&mut flow.inlines, start, &target, &file, place),
            Method::Target(name) => self.mark(flow, &name)?,
            Method::Empty => self.lose(What::Field, How::Dropped, place),
            Method::SoftHyphen => flow.inlines.push(Inline::text('\u{ad}')),
            Method::Index(words) => {
                let words = words.replace('\\', "\\\\").replace('"', "\\\"");
                flow.wrap(start, FieldKind::Word(format!("XE \"{words}\"")));
            }
            Method::Live(_) if field.is_split => self.lose(What::Field, How::Replaced, place),
            Method::Live(kind) => {
                self.has_page_number |= kind == FieldKind::PageNumber;
                flow.wrap(start, kind);
            }
            Method::NoteNumber if self.is_in_note => {
                let props = flow.props_from(start);
                flow.inlines.truncate(start);
                flow.inlines.push(Inline { props, ..Inline::new(InlineKind::NoteNumber) });
            }
            Method::NoteNumber => self.lose(What::Field, How::Replaced, place),
            Method::Note { has_mark } => {
                let blocks = match one.text() {
                    Some(name) if !field.is_split => self.note_text(name)?,
                    _ => None,
                };
                let Some(blocks) = blocks else {
                    self.lose(What::Note, How::Dropped, place);
                    return Ok(());
                };
                self.budget.memory(size_of::<Note>())?;
                let props = flow.props_from(start);
                let shown: String = flow.inlines.drain(start..).filter_map(letters).collect();
                let id = NoteId(self.document.notes.len() as u32);
                self.document.notes.push(Note {
                    kind: if one.item("endDoc").is_some() { NoteKind::Endnote } else { NoteKind::Footnote },
                    mark: (has_mark && !shown.is_empty()).then(|| shown.into()),
                    blocks,
                });
                flow.inlines.push(Inline { props, ..Inline::new(InlineKind::Note(id)) });
            }
        }
        Ok(())
    }

    /// Makes a link of what comes from here on, if it goes to a place that is there.
    fn link(&mut self, inlines: &mut Vec<Inline>, start: usize, target: &str, file: &str, place: usize) {
        let address = match (file.is_empty(), target.is_empty()) {
            (true, false) if self.has_target(target) => format!("#{target}"),
            (false, true) => file.to_owned(),
            (false, false) => format!("{file}#{target}"),
            // It goes to a place in a file that is not named.
            _ => return self.lose(What::Field, How::Replaced, place),
        };
        let result = inlines.split_off(start.min(inlines.len()));
        if !result.is_empty() {
            let field = Field { kind: FieldKind::Link(address), result };
            inlines.push(Inline::new(InlineKind::Field(field)));
        }
    }

    /// Marks a place that links go to.
    fn mark(&mut self, flow: &mut Flow, name: &str) -> Result<(), Error> {
        if !name.is_empty() && !self.named.contains(name) {
            self.budget.memory(2 * size_of::<Inline>() + 2 * name.len())?;
            self.named.insert(name.to_owned());
            for end in [Bookmark::Start(name.into()), Bookmark::End(name.into())] {
                flow.inlines.push(Inline::new(InlineKind::Bookmark(end)));
            }
        }
        Ok(())
    }
}

fn letters(inline: Inline) -> Option<String> {
    if let InlineKind::Text(text) = inline.kind { Some(text) } else { None }
}

impl Flow {
    /// Puts letters in the paragraph.
    fn letters(&mut self, letters: &mut String, props: &CharProps) {
        if letters.is_empty() {
            return;
        }
        // Those that look the same as the ones before them go on there, but not in a field that starts here.
        let start = self.fields.iter().map(|field| field.start).max().unwrap_or(0);
        if self.inlines.len() > start
            && let Some(Inline { kind: InlineKind::Text(text), props: before, .. }) = self.inlines.last_mut()
            && before == props
        {
            text.push_str(letters);
            letters.clear();
        } else {
            let kind = InlineKind::Text(mem::take(letters));
            self.inlines.push(Inline { props: props.clone(), ..Inline::new(kind) });
        }
    }

    /// Where a paragraph goes: one that is not in a cell ends the table before it.
    fn blocks_mut_for_paragraph(&mut self) -> &mut Vec<Block> {
        if self.row.is_none() {
            self.end_table();
        }
        &mut self.blocks
    }

    fn end_row(&mut self) {
        if let Some(mut row) = self.row.take() {
            // What stands behind the last cell of a row that does not end is in it.
            let rest = self.blocks.split_off(self.cell.min(self.blocks.len()));
            if let Some(last) = row.cells.last_mut() {
                last.blocks.extend(rest);
                self.rows.push(row);
            } else {
                self.blocks.extend(rest);
            }
        }
    }

    fn end_table(&mut self) {
        self.end_row();
        if !self.rows.is_empty() {
            self.blocks.push(Block::Table(Table { rows: mem::take(&mut self.rows) }));
        }
    }

    fn props_from(&self, start: usize) -> CharProps {
        self.inlines.get(start).map(|inline| inline.props.clone()).unwrap_or_default()
    }

    /// Makes a field of what comes from here on.
    fn wrap(&mut self, start: usize, kind: FieldKind) {
        let props = self.props_from(start);
        let result = self.inlines.split_off(start);
        self.inlines.push(Inline { props, ..Inline::new(InlineKind::Field(Field { kind, result })) });
    }
}
