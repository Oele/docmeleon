//! What only some formats have, told as lost by the writers of the others.

use docmeleon_core::{Budget, Color, Error, How, Losses, Place, What};

use crate::{
    Block, Borders, Document, Inline, InlineKind, NoteNumbers, NumberKind, ParaProps, StyleKind,
    VerticalAlign,
};

/// Something that a document may have and many a format has not.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Feature {
    /// Lists. Their numbers and signs become text.
    Lists,
    /// Lines around paragraphs and a colour behind them.
    Borders,
    /// Words parted at the ends of lines.
    Hyphenation,
    /// Places with names.
    Bookmarks,
    /// Columns that are not all as wide.
    UnevenColumns,
    /// Page numbers that are not Arabic.
    PageNumbers,
    /// Text in the middle or at the bottom of a page.
    PageAlign,
    /// Notes with other numbers than 1, 2, 3 through all of the text.
    NoteNumbers,
    /// Notes with a mark of the writer's own.
    NoteMarks,
    /// What pictures show, in words.
    Descriptions,
}

/// Counts as lost what a document has of these things, but for those that a format `has`.
pub fn tell_absent(
    document: &Document,
    has: &[Feature],
    losses: &mut Losses,
    budget: &mut Budget,
) -> Result<(), Error> {
    let mut teller = Teller { has, losses, budget, depth: 0 };
    let Document { default_paras, styles, sections, notes, footnotes, endnotes, .. } = document;
    teller.paras(default_paras);
    for style in styles.iter().filter(|style| style.kind == StyleKind::Paragraph) {
        teller.budget.work(1)?;
        teller.paras(&style.paras);
    }
    for section in sections {
        teller.lose(
            Feature::UnevenColumns,
            !section.columns.uneven.is_empty(),
            What::Section,
            How::Approximated,
        );
        teller.lose(
            Feature::PageNumbers,
            section.page_numbers != NumberKind::Decimal,
            What::Section,
            How::Dropped,
        );
        teller.lose(Feature::PageAlign, section.align != VerticalAlign::Top, What::Section, How::Dropped);
        for bands in [&section.headers, &section.footers] {
            for blocks in [&bands.other, &bands.first, &bands.even].into_iter().flatten() {
                teller.blocks(blocks)?;
            }
        }
        teller.blocks(&section.blocks)?;
    }
    for note in notes {
        teller.lose(Feature::NoteMarks, note.mark.is_some(), What::Note, How::Replaced);
        teller.blocks(&note.blocks)?;
    }
    for (kind, numbers) in [(crate::NoteKind::Footnote, footnotes), (crate::NoteKind::Endnote, endnotes)] {
        let has_some = notes.iter().any(|note| note.kind == kind && note.mark.is_none());
        let is_other = *numbers != NoteNumbers::default();
        teller.lose(Feature::NoteNumbers, has_some && is_other, What::Note, How::Approximated);
    }
    Ok(())
}

struct Teller<'a> {
    has: &'a [Feature],
    losses: &'a mut Losses,
    budget: &'a mut Budget,
    depth: usize,
}

impl Teller<'_> {
    fn lose(&mut self, feature: Feature, is_there: bool, what: What, how: How) {
        if is_there && !self.has.contains(&feature) {
            self.losses.add(what, how, Place::Document);
        }
    }

    fn paras(&mut self, paras: &ParaProps) {
        let has_lines = paras.borders.is_some_and(|b| b != Borders { room: b.room, ..Borders::default() });
        let has_color = !matches!(paras.background, None | Some(Color::Auto));
        self.lose(Feature::Borders, has_lines || has_color, What::ParagraphFormat, How::Dropped);
        self.lose(Feature::Hyphenation, paras.hyphenation == Some(true), What::ParagraphFormat, How::Dropped);
    }

    fn blocks(&mut self, blocks: &[Block]) -> Result<(), Error> {
        self.depth += 1;
        self.budget.depth(self.depth)?;
        for block in blocks {
            self.budget.work(1)?;
            match block {
                Block::Paragraph(p) => {
                    self.paras(&p.props);
                    let is_item = p.label.as_ref().is_some_and(|label| label.item.is_some());
                    self.lose(Feature::Lists, is_item, What::List, How::Replaced);
                    self.inlines(&p.inlines)?;
                }
                Block::Table(table) => {
                    for cell in table.rows.iter().flat_map(|row| &row.cells) {
                        self.blocks(&cell.blocks)?;
                    }
                }
            }
        }
        self.depth -= 1;
        Ok(())
    }

    fn inlines(&mut self, inlines: &[Inline]) -> Result<(), Error> {
        self.depth += 1;
        self.budget.depth(self.depth)?;
        self.budget.work(inlines.len())?;
        for inline in inlines {
            match &inline.kind {
                // Each has two ends.
                InlineKind::Bookmark(crate::Bookmark::Start(_)) => {
                    self.lose(Feature::Bookmarks, true, What::Bookmark, How::Dropped);
                }
                InlineKind::Picture(placed) => {
                    let has_words = placed.description.is_some();
                    self.lose(Feature::Descriptions, has_words, What::Description, How::Dropped);
                }
                InlineKind::Field(field) => self.inlines(&field.result)?,
                _ => {}
            }
        }
        self.depth -= 1;
        Ok(())
    }
}
