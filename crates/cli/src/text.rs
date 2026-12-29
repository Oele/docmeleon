//! The text of a document, without any looks.

use docmeleon::text::{Block, Break, Document, Inline, InlineKind, Note};

/// How many paragraphs it has, those in tables, headers and notes too.
pub(crate) fn paragraphs(document: &Document) -> usize {
    fn count(blocks: &[Block]) -> usize {
        let cells = |block: &Block| match block {
            Block::Paragraph(_) => 1,
            Block::Table(table) => {
                table.rows.iter().flat_map(|row| &row.cells).map(|cell| count(&cell.blocks)).sum()
            }
        };
        blocks.iter().map(cells).sum()
    }
    let bands = document.sections.iter().flat_map(|section| [&section.headers, &section.footers]);
    let bands = bands.flat_map(|bands| [&bands.first, &bands.other, &bands.even]).flatten();
    let texts = document.sections.iter().map(|section| &section.blocks);
    let notes = document.notes.iter().map(|note| &note.blocks);
    bands.chain(texts).chain(notes).map(|blocks| count(blocks)).sum()
}

/// The main text: a line for each paragraph, tabs between the cells of a table, and the notes after it. Headers and footers
/// stay out.
pub(crate) fn of(document: &Document) -> String {
    let mut out = String::new();
    let marks = marks(document);
    for section in &document.sections {
        blocks(&section.blocks, &marks, &mut out);
    }
    for (mark, note) in marks.iter().zip(&document.notes) {
        out.push_str(mark);
        out.push(' ');
        blocks(&note.blocks, &marks, &mut out);
    }
    out
}

/// What stands for each note: its own mark, or its number among those without one.
fn marks(document: &Document) -> Vec<String> {
    let mut count = 0;
    let mark = |note: &Note| match &note.mark {
        Some(mark) => format!("[{mark}]"),
        None => {
            count += 1;
            format!("[{count}]")
        }
    };
    document.notes.iter().map(mark).collect()
}

fn blocks(all: &[Block], marks: &[String], out: &mut String) {
    for block in all {
        match block {
            Block::Paragraph(p) => {
                inlines(p.typed_label(), marks, out);
                inlines(&p.inlines, marks, out);
                out.push('\n');
            }
            Block::Table(table) => {
                for row in &table.rows {
                    for (i, cell) in row.cells.iter().enumerate() {
                        if i > 0 {
                            out.push('\t');
                        }
                        let mut text = String::new();
                        blocks(&cell.blocks, marks, &mut text);
                        out.push_str(&text.trim_end_matches('\n').replace('\n', " "));
                    }
                    out.push('\n');
                }
            }
        }
    }
}

fn inlines(all: &[Inline], marks: &[String], out: &mut String) {
    for inline in all {
        match &inline.kind {
            InlineKind::Text(text) => out.push_str(text),
            InlineKind::Tab => out.push('\t'),
            InlineKind::LineBreak => out.push('\n'),
            InlineKind::Break(Break::Page) => out.push('\u{c}'),
            InlineKind::Note(id) => out.push_str(marks.get(id.0 as usize).map_or("", String::as_str)),
            InlineKind::Field(field) => inlines(&field.result, marks, out),
            _ => {}
        }
    }
}
