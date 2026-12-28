//! What a document comes to, whichever way it says it.

use std::cell::RefCell;
use std::collections::BTreeSet;
use std::fmt::Write;
use std::sync::Arc;

use docmeleon_text::*;

struct Looker<'a> {
    document: &'a Document,
    plain_chars: &'a CharProps,
    plain_paras: &'a ParaProps,
    lines: Vec<String>,
    /// The fonts that letters have.
    fonts: RefCell<BTreeSet<Arc<str>>>,
}

/// The document as lines, one for each paragraph, row and section, with everything that holds there. Two documents that
/// come to the same have the same lines, whether a style says a thing or the text does. `plain_chars` and `plain_paras`
/// are what a format means where nothing is said.
pub fn look(document: &Document, plain_chars: &CharProps, plain_paras: &ParaProps) -> Vec<String> {
    let mut looker =
        Looker { document, plain_chars, plain_paras, lines: Vec::new(), fonts: RefCell::default() };
    let Document { info, default_tab, even_pages_differ, mirrored_margins, shared_room, .. } = document;
    looker
        .lines
        .push(format!("{info:?} tab {default_tab:?} even {even_pages_differ} mirrored {mirrored_margins} shared {shared_room}"));
    for (i, style) in document.styles.iter().enumerate() {
        let id = Some(StyleId(i as u32));
        let look = match style.kind {
            StyleKind::Character => format!("{:?}", document.chars_of_style(id)),
            StyleKind::Paragraph => {
                let chars = document.chars_at(&CharProps::default(), None, id).over(plain_chars);
                format!("{chars:?} {:?}", document.paras_at(&ParaProps::default(), id).over(plain_paras))
            }
        };
        let Style { name, kind, based_on, next, item, .. } = style;
        looker.lines.push(format!("style {name:?} {kind:?} on {based_on:?} next {next:?} {item:?} {look}"));
    }
    let Document { lists, footnotes, endnotes, .. } = document;
    looker.lines.push(format!("notes {footnotes:?} {endnotes:?}"));
    looker.lines.extend(lists.iter().flat_map(|list| &list.levels).map(|level| format!("level {level:?}")));
    for section in &document.sections {
        let Section {
            start, page, columns, first_page, first_page_differs, headers, footers, blocks, ..
        } = section;
        let Section { align, page_numbers, .. } = section;
        looker
            .lines
            .push(format!("{start:?} {page:?} {columns:?} {align:?} {page_numbers:?} from {first_page:?} first {first_page_differs}"));
        for (name, bands) in [("header", headers), ("footer", footers)] {
            for (pages, blocks) in [("other", &bands.other), ("first", &bands.first), ("even", &bands.even)] {
                if let Some(blocks) = blocks {
                    looker.lines.push(format!("{name} {pages}"));
                    looker.blocks(blocks);
                }
            }
        }
        looker.lines.push("text".to_owned());
        looker.blocks(blocks);
    }
    // What is said of the fonts that letters have, where it is not what their names tell.
    let known = document.known_fonts();
    let fonts = looker.fonts.take().into_iter().map(|name| known.get(&name)).filter(Font::says_more);
    looker.lines.extend(fonts.map(|font| format!("{font:?}")));
    looker.lines
}

impl Looker<'_> {
    fn blocks(&mut self, blocks: &[Block]) {
        self.lines.push("(".to_owned());
        for block in blocks {
            match block {
                Block::Paragraph(p) => self.paragraph(p),
                Block::Table(table) => {
                    self.lines.push("table".to_owned());
                    table.rows.iter().for_each(|row| self.row(row));
                }
            }
        }
        self.lines.push(")".to_owned());
    }

    fn row(&mut self, row: &Row) {
        let Row { cells, alignment, left, height, padding, heading, keep_together } = row;
        self.lines
            .push(format!("row {alignment:?} {left:?} {height:?} {padding:?} {heading} {keep_together}"));
        for cell in cells {
            let Cell { width, join, borders, fill, align, blocks } = cell;
            self.lines.push(format!("cell {width:?} {join:?} {borders:?} {fill:?} {align:?}"));
            self.blocks(blocks);
        }
    }

    fn paragraph(&mut self, p: &Paragraph) {
        let paras = self.document.paras_at(&p.props, p.style).over(self.plain_paras);
        let mark = self.document.chars_at(&p.mark, None, p.style).over(self.plain_chars);
        let mut line = format!("paragraph {:?} {paras:?}", p.style);
        let mut notes = Vec::new();
        if let Some(label) = &p.label {
            write!(line, "\n    label {:?}", label.item).unwrap();
            self.inlines(&label.inlines, p.style, &mut line, &mut notes);
            line.push_str("\n    text");
        }
        self.inlines(&p.inlines, p.style, &mut line, &mut notes);
        write!(line, "\n    mark {mark:?}").unwrap();
        self.lines.push(line);
        for note in notes {
            match self.document.notes.get(note.0 as usize) {
                Some(note) => {
                    self.lines.push(format!("note {:?} {:?}", note.kind, note.mark));
                    self.blocks(&note.blocks);
                }
                None => self.lines.push("no note".to_owned()),
            }
        }
    }

    fn inlines(
        &self,
        inlines: &[Inline],
        style: Option<StyleId>,
        line: &mut String,
        notes: &mut Vec<NoteId>,
    ) {
        let mut last = String::new();
        for inline in inlines {
            let chars = self.document.chars_at(&inline.props, inline.style, style).over(self.plain_chars);
            let looks = format!("{:?} {chars:?}", inline.style);
            if let InlineKind::Text(text) = &inline.kind {
                if !text.is_empty() {
                    self.fonts.borrow_mut().extend(chars.font);
                }
                // Pieces of text that look the same are one.
                if looks != last {
                    write!(line, "\n    {looks}: ").unwrap();
                }
                write!(line, "{}", text.escape_debug()).unwrap();
                last = looks;
                continue;
            }
            last.clear();
            write!(line, "\n    {looks}: ").unwrap();
            match &inline.kind {
                InlineKind::Note(id) => {
                    line.push_str("Note");
                    notes.push(*id);
                }
                InlineKind::Picture(placed) => {
                    let PlacedPicture { width, height, crop, description, .. } = placed;
                    let picture = self.document.pictures.get(placed.picture.0 as usize);
                    write!(line, "Picture {width:?} {height:?} {crop:?} {description:?} {picture:?}")
                        .unwrap();
                }
                InlineKind::Field(field) => {
                    write!(line, "Field {:?} [", field.kind).unwrap();
                    self.inlines(&field.result, style, line, notes);
                    line.push(']');
                }
                kind => write!(line, "{kind:?}").unwrap(),
            }
        }
    }
}
