//! From paragraphs of columns to a document.

use docmeleon_core::{Budget, Error, How, Length, Limits, Losses, What};
use docmeleon_text::{
    Alignment, Bands, Block, CharProps, Document, Info, Inline, InlineKind, Note, NoteId, NoteKind,
    ParaProps, Paragraph, Row, Section, Style, StyleId, StyleKind,
};

use crate::file::File;
use crate::flow::{Flow, Kept, Where};
use crate::model::{Book, Item, Kind, Para, Pitch};
use crate::{grid, new, old, signs};

/// All letters are as wide as those of a typewriter. No other program has these.
const FONT: &str = "Courier New";

/// Reads the document in a file, and says what of it the document does not have.
pub fn read(file: &File<'_>, limits: &Limits) -> Result<(Document, Losses), Error> {
    let mut budget = Budget::new(limits);
    budget.work(file.to_bytes().len())?;
    let book = if file.has_nodes() { new::read(file, &mut budget)? } else { old::read(file, &mut budget)? };
    let Book {
        mut fonts,
        set,
        page,
        pitch,
        first_page,
        first_note,
        author,
        styles,
        main,
        bands,
        notes,
        losses,
    } = book;
    // Letters of that font are three fifths of their size wide.
    let size = pitch.columns(1).scaled(5, 3);
    for face in fonts.iter_mut().flatten() {
        face.props.size = face.props.size.map(|_| size.scaled(3, 4));
    }
    let mut document = Document {
        info: Info { author: author.filter(|name| !name.is_empty()), ..Info::default() },
        default_chars: CharProps { font: Some(FONT.into()), size: Some(size), ..CharProps::default() },
        default_tab: Some(pitch.columns(5)),
        ..Document::default()
    };
    for (name, props) in styles {
        let kind = StyleKind::Paragraph;
        document.styles.push(Style { name, kind, paras: props, ..Style::default() });
    }
    if let Some(first) = first_note {
        document.footnotes.start = first;
    }
    let marked = notes.iter().zip(0..).map(|((mark, _), number)| (*mark, NoteId(number))).collect();
    let flow = Flow { budget: &mut budget, losses, fonts, set, marked, notes: Vec::new(), here: Where::Text };
    let width = page.width - page.margins.left - page.margins.right;
    let mut reader = Reader { flow, pitch, width, styles: document.styles.clone() };

    let mut section = Section { page, first_page, ..Section::default() };
    section.blocks = reader.blocks(&main)?;
    reader.flow.here = Where::Band;
    for (band, paras) in &bands {
        let place = paras.first().map_or(0, |para| para.place);
        let which: &mut Bands = if band.is_footer { &mut section.footers } else { &mut section.headers };
        let slot = match band.pages {
            b'D' => &mut which.other,
            b'E' => &mut which.even,
            b'1' => &mut which.first,
            _ => {
                reader.flow.lose(What::Header, How::Dropped, place);
                continue;
            }
        };
        *slot = Some(reader.blocks(paras)?);
        document.even_pages_differ |= band.pages == b'E';
        section.first_page_differs |= band.pages == b'1';
    }
    reader.flow.here = Where::Note;
    for (mark, paras) in &notes {
        // One that nothing in the text asks for.
        if reader.flow.marked.iter().any(|(own, _)| own == mark && *own != 0) {
            let place = paras.first().map_or(0, |para| para.place);
            reader.flow.lose(What::Note, How::Dropped, place);
        }
        let blocks = reader.blocks(paras)?;
        document.notes.push(Note { kind: NoteKind::Footnote, mark: None, blocks });
    }
    for paras in std::mem::take(&mut reader.flow.notes) {
        let blocks = reader.blocks(&paras)?;
        document.notes.push(Note { kind: NoteKind::Footnote, mark: None, blocks });
    }
    let losses = reader.flow.losses;
    if section.blocks.is_empty() {
        section.blocks.push(Block::Paragraph(Paragraph::default()));
    }
    document.sections = vec![section];
    Ok((document, losses))
}

struct Reader<'b> {
    flow: Flow<'b>,
    pitch: Pitch,
    /// How wide the text is.
    width: Length,
    styles: Vec<Style>,
}

/// How many letters the longest line has.
fn widest(inlines: &[Inline]) -> usize {
    let lines = inlines.split(|inline| matches!(inline.kind, InlineKind::LineBreak));
    let letters = |inline: &Inline| match &inline.kind {
        InlineKind::Text(text) => text.chars().filter(|&c| !signs::is_combining(c)).count(),
        _ => 1,
    };
    lines.map(|line| line.iter().map(letters).sum()).max().unwrap_or(0)
}

impl Reader<'_> {
    fn blocks(&mut self, paras: &[Para]) -> Result<Vec<Block>, Error> {
        let mut blocks = Vec::new();
        // The rows of a table that may go on.
        let mut rows: Vec<Row> = Vec::new();
        let mut starts_page = false;
        for para in paras {
            self.flow.budget.memory(size_of::<Block>())?;
            let own = std::mem::take(&mut starts_page);
            starts_page = para.ends_page;
            if para.kind == Kind::Table || grid::alone(&para.items).is_some_and(grid::is_table) {
                self.table(para, own, &mut rows, &mut blocks)?;
                continue;
            }
            if !rows.is_empty() {
                blocks.push(grid::table(std::mem::take(&mut rows)));
            }
            blocks.push(self.paragraph(para, &para.items, own)?);
        }
        if !rows.is_empty() {
            blocks.push(grid::table(rows));
            // Something follows each table.
            blocks.push(Block::Paragraph(Paragraph::default()));
        }
        Ok(blocks)
    }

    fn table(
        &mut self,
        para: &Para,
        starts_page: bool,
        rows: &mut Vec<Row>,
        blocks: &mut Vec<Block>,
    ) -> Result<(), Error> {
        let left = para.props.left.unwrap_or(Length::ZERO);
        let mut starts_page = starts_page;
        for line in para.items.split(|item| matches!(item, Item::LineEnd | Item::PageEnd)) {
            match grid::alone(line).filter(|_| !starts_page) {
                Some(grid) => grid::rows(&mut self.flow, grid, self.pitch, left, rows)?,
                None => {
                    if !rows.is_empty() {
                        blocks.push(grid::table(std::mem::take(rows)));
                    }
                    blocks.push(self.paragraph(para, line, std::mem::take(&mut starts_page))?);
                }
            }
        }
        Ok(())
    }

    fn paragraph(&mut self, para: &Para, items: &[Item], starts_page: bool) -> Result<Block, Error> {
        let mut props = para.props.clone();
        let (inlines, mut kept) = self.flow.inlines(items)?;
        if para.kind == Kind::Drawing {
            kept = Kept::Drawing;
        }
        if kept == Kept::Drawing {
            // The rows are closer to each other than lines of text.
            props.line_spacing = None;
            // Each of them would be put in the middle by itself.
            let part = match props.alignment {
                Some(Alignment::Center) => 2,
                Some(Alignment::Right) => 1,
                _ => 0,
            };
            if part > 0 {
                let indents = props.left.unwrap_or(Length::ZERO) + props.right.unwrap_or(Length::ZERO);
                let room = self.width - indents - self.pitch.columns(widest(&inlines));
                props.left =
                    Some(props.left.unwrap_or(Length::ZERO) + room.max(Length::ZERO).scaled(1, part));
                props.first_line = None;
                props.alignment = None;
            }
        }
        if kept != Kept::Nothing && props.alignment == Some(Alignment::Justify) {
            // Lines that end by themselves would be filled.
            props.alignment = None;
        }
        props.page_break_before = starts_page.then_some(true);
        let style = para.style.map(|number| StyleId(number as u32));
        if let Some(own) = para.style.and_then(|number| self.styles.get(number)) {
            props = props.beyond(&own.paras, &ParaProps::default());
        }
        Ok(Block::Paragraph(Paragraph { style, props, inlines, ..Paragraph::default() }))
    }
}
