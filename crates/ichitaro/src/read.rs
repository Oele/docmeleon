//! From lines of pieces to a document.

use std::collections::HashMap;

use docmeleon_core::{Budget, Error, How, Length, Limits, Losses, Place, What};
use docmeleon_text::{
    Block, Break, CharProps, Document, Field, FieldKind, Inline, InlineKind, LineSpacing, Note, NoteId,
    NoteKind, ParaProps, Paragraph, Picture, PictureId, PlacedPicture, Section,
};

use crate::file::{File, Version};
use crate::model::{Book, Column, End, HALF, Line, Piece, Thing};
use crate::{grid, new, old};

/// Reads the document in a file, and says what of it the document does not have.
pub fn read(file: &File<'_>, limits: &Limits) -> Result<(Document, Losses), Error> {
    let mut budget = Budget::new(limits);
    budget.work(file.data().len())?;
    let book = match file.version() {
        Version::Eight => new::read(file, &mut budget)?,
        _ => old::read(file, &mut budget)?,
    };
    let Book {
        info,
        page,
        first_page,
        font,
        size,
        pitch,
        column,
        looks,
        mut lines,
        header,
        notes,
        frames,
        pictures,
        losses,
    } = book;
    grid::level(&mut lines, |look| looks.get(look).is_some_and(|props| props.size.is_some()), &mut budget)?;
    let mut document = Document {
        info,
        default_chars: CharProps { font, size: Some(size), ..CharProps::default() },
        default_paras: ParaProps { line_spacing: Some(LineSpacing::AtLeast(pitch)), ..ParaProps::default() },
        default_tab: Some(column.scaled(i64::from(8 * HALF), 1)),
        ..Document::default()
    };
    let mut maker = Maker {
        budget,
        losses,
        looks,
        column,
        pitch,
        width: page.width - page.margins.left - page.margins.right,
        size,
        notes: notes.iter().zip(0..).map(|((number, _), at)| (*number, (NoteId(at), false))).collect(),
    };
    let mut section = Section { page, first_page, ..Section::default() };
    section.blocks = maker.blocks(&lines)?;
    for frame in &frames {
        if frame.iter().any(|line| !line.pieces.is_empty()) {
            maker.lose(What::Object, How::Approximated);
            let mut blocks = maker.blocks(frame)?;
            section.blocks.append(&mut blocks);
        }
    }
    // They stand somewhere on a page, which is not in the text.
    for (number, (kind, data, size)) in (0..).zip(pictures) {
        maker.lose(What::Object, How::Approximated);
        let [width, height] = size.map_or([None; 2], |size| size.map(Some));
        let placed = PlacedPicture { width, height, ..PlacedPicture::new(PictureId(number)) };
        let inlines = vec![Inline::new(InlineKind::Picture(placed))];
        let props = ParaProps { line_spacing: Some(LineSpacing::default()), ..ParaProps::default() };
        section.blocks.push(Block::Paragraph(Paragraph { props, inlines, ..Paragraph::default() }));
        document.pictures.push(Picture { kind, data: data.into() });
    }
    if !header.is_empty() {
        section.headers.other = Some(maker.blocks(&header)?);
    }
    for (number, lines) in &notes {
        // One that nothing in the text asks for.
        if maker.notes.get(number).is_none_or(|(_, is_used)| !is_used) {
            maker.lose(What::Note, How::Dropped);
        }
        let blocks = maker.blocks(lines)?;
        document.notes.push(Note { kind: NoteKind::Footnote, mark: None, blocks });
    }
    if section.blocks.is_empty() {
        section.blocks.push(Block::Paragraph(Paragraph::default()));
    }
    document.sections = vec![section];
    Ok((document, maker.losses))
}

struct Maker {
    budget: Budget,
    losses: Losses,
    looks: Vec<CharProps>,
    column: Length,
    pitch: Length,
    /// How wide the text is.
    width: Length,
    size: Length,
    /// The notes by their numbers, and whether the text has asked for each.
    notes: HashMap<u32, (NoteId, bool)>,
}

fn empty(props: ParaProps) -> Block {
    Block::Paragraph(Paragraph { props, ..Paragraph::default() })
}

impl Maker {
    fn lose(&mut self, what: What, how: How) {
        self.losses.add(what, how, Place::Document);
    }

    fn blocks(&mut self, lines: &[Line]) -> Result<Vec<Block>, Error> {
        let mut blocks = Vec::new();
        let mut starts_page = false;
        let is_one = |line: &Line, next: &Line| {
            grid::has_rules(line) && grid::has_rules(next) && line.end != End::Page
        };
        for group in lines.chunk_by(is_one) {
            self.budget.memory(size_of::<Block>() * group.len())?;
            if group.iter().any(grid::has_uprights) {
                if starts_page {
                    let inlines = vec![Inline::new(InlineKind::Break(Break::Page))];
                    blocks.push(Block::Paragraph(Paragraph { inlines, ..Paragraph::default() }));
                }
                // Two tables next to each other would be one.
                if matches!(blocks.last(), Some(Block::Table(_))) {
                    blocks.push(empty(ParaProps::default()));
                }
                blocks.push(self.table(group)?);
            } else {
                for line in group {
                    let page_break_before = std::mem::take(&mut starts_page).then_some(true);
                    let block = self.paragraph(line, page_break_before)?;
                    blocks.push(block);
                }
            }
            starts_page = group.last().is_some_and(|line| line.end == End::Page);
        }
        if starts_page {
            let inlines = vec![Inline::new(InlineKind::Break(Break::Page))];
            blocks.push(Block::Paragraph(Paragraph { inlines, ..Paragraph::default() }));
        } else if matches!(blocks.last(), Some(Block::Table(_))) {
            // Something follows each table.
            blocks.push(empty(ParaProps::default()));
        }
        Ok(blocks)
    }

    fn table(&mut self, lines: &[Line]) -> Result<Block, Error> {
        let mut budget = self.budget.clone();
        let (column, pitch) = (self.column, self.pitch);
        let table = grid::table(lines, column, pitch, &mut budget, |budget, lines| {
            std::mem::swap(budget, &mut self.budget);
            let mut blocks = Vec::new();
            for line in lines {
                let mut inlines = self.inlines(line)?;
                trim(&mut inlines);
                blocks.push(Block::Paragraph(Paragraph { inlines, ..Paragraph::default() }));
            }
            // The row is as high as its lines are, also without these.
            while blocks.len() > 1
                && matches!(blocks.last(), Some(Block::Paragraph(paragraph)) if paragraph.is_empty())
            {
                blocks.pop();
            }
            if blocks.is_empty() {
                blocks.push(empty(ParaProps::default()));
            }
            self.budget.memory(size_of::<Block>() * blocks.len())?;
            std::mem::swap(budget, &mut self.budget);
            Ok(blocks)
        })?;
        self.budget = budget;
        Ok(Block::Table(table))
    }

    /// A line without rules up and down. One across is a border of the paragraph.
    fn paragraph(&mut self, line: &Line, page_break_before: Option<bool>) -> Result<Block, Error> {
        let of = |columns: Column| self.column.scaled(i64::from(columns), 1);
        let mut props = ParaProps { alignment: line.alignment, page_break_before, ..ParaProps::default() };
        if let Some((first, others)) = line.indents {
            props.left = Some(of(others));
            props.first_line = Some(of(first) - of(others)).filter(|first| *first != Length::ZERO);
        }
        let rules = [grid::across(line, false), grid::across(line, true)].concat();
        if let [(from, _, border), ..] = rules[..] {
            let to = rules.iter().map(|&(_, to, _)| to).max().unwrap_or(from);
            let mut borders = docmeleon_text::Borders::default();
            borders.sides.bottom = Some(border);
            props.borders = Some(borders);
            props.left = Some(of(from));
            props.right = Some((self.width - of(to)).max(Length::ZERO));
        }
        if let Some(pitch) = line.pitch {
            let is_close = pitch < self.size.scaled(19, 20);
            if is_close {
                // The letters of two lines would stand in each other.
                self.lose(What::ParagraphFormat, How::Approximated);
            }
            props.line_spacing = Some(LineSpacing::Exactly(if is_close { self.size } else { pitch }));
        }
        let pieces: Vec<&Piece> = line.pieces.iter().filter(|piece| !piece.thing.is_rule()).collect();
        let mut inlines = self.inlines(&pieces)?;
        if !rules.is_empty() {
            trim(&mut inlines);
        }
        Ok(Block::Paragraph(Paragraph { props, inlines, ..Paragraph::default() }))
    }

    fn inlines(&mut self, pieces: &[&Piece]) -> Result<Vec<Inline>, Error> {
        let mut inlines = Vec::new();
        for piece in pieces {
            self.budget.memory(size_of::<Inline>())?;
            let props = self.looks.get(piece.look).cloned().unwrap_or_default();
            let kind = match &piece.thing {
                Thing::Text(text) => InlineKind::Text(text.clone()),
                Thing::Tab => InlineKind::Tab,
                Thing::Link(target, text) => {
                    let result = vec![Inline { props: props.clone(), ..Inline::text(text.as_str()) }];
                    InlineKind::Field(Field { kind: FieldKind::Link(target.clone()), result })
                }
                Thing::PageNumber => {
                    InlineKind::Field(Field { kind: FieldKind::PageNumber, result: Vec::new() })
                }
                Thing::Note(number) => match self.notes.get_mut(number) {
                    Some((note, is_used)) if !*is_used => {
                        *is_used = true;
                        InlineKind::Note(*note)
                    }
                    _ => {
                        self.lose(What::Note, How::Dropped);
                        continue;
                    }
                },
                Thing::Upright(..) | Thing::Across(_) | Thing::Below(_) => continue,
            };
            if let InlineKind::Text(text) = &kind {
                self.budget.memory(text.len())?;
            }
            inlines.push(Inline { props, ..Inline::new(kind) });
        }
        Ok(inlines)
    }
}

/// Takes the blanks away with which a line goes on up to a rule.
fn trim(inlines: &mut Vec<Inline>) {
    while let Some(last) = inlines.last_mut() {
        let InlineKind::Text(text) = &mut last.kind else { break };
        text.truncate(text.trim_end().len());
        if !text.is_empty() {
            break;
        }
        inlines.pop();
    }
}
