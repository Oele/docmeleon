//! What only some formats have, told as lost by the writers of the others.

use docmeleon_core::{Budget, Color, Error, How, Length, Losses, Place, What};

use crate::{
    Block, Borders, CharProps, Document, Inline, InlineKind, NoteNumbers, NumberKind, ParaProps, Paragraph,
    StyleId, StyleKind, VerticalAlign,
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
    /// Room between paragraphs that is the larger of what both ask for ([`Document::shared_room`]).
    SharedRoom,
    /// Letters closer in pairs.
    Kerning,
}

/// Counts as lost what a document has of these things, but for those that a format `has`.
pub fn tell_absent(
    document: &Document,
    has: &[Feature],
    losses: &mut Losses,
    budget: &mut Budget,
) -> Result<(), Error> {
    let mut rooms = None;
    if document.shared_room && !has.contains(&Feature::SharedRoom) {
        let full = document.styles_in_full(budget)?;
        rooms = Some(full.iter().map(|(_, paras)| room(paras)).collect());
    }
    let mut teller = Teller { has, losses, budget, depth: 0, default_paras: &document.default_paras, rooms };
    let Document { default_paras, styles, sections, notes, footnotes, endnotes, .. } = document;
    teller.paras(default_paras);
    teller.chars(&document.default_chars);
    for style in styles {
        teller.budget.work(1)?;
        teller.chars(&style.chars);
        if style.kind == StyleKind::Paragraph {
            teller.paras(&style.paras);
        }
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

/// The room above and below paragraphs, and whether there is none between those of the same style.
type Room = (Option<Length>, Option<Length>, Option<bool>);

fn room(paras: &ParaProps) -> Room {
    (paras.above, paras.below, paras.none_between_same)
}

struct Teller<'a> {
    has: &'a [Feature],
    losses: &'a mut Losses,
    budget: &'a mut Budget,
    depth: usize,
    default_paras: &'a ParaProps,
    /// The room above and below paragraphs of each style, if two paragraphs share it and the format does not know that.
    rooms: Option<Vec<Room>>,
}

impl Teller<'_> {
    fn lose(&mut self, feature: Feature, is_there: bool, what: What, how: How) {
        if is_there && !self.has.contains(&feature) {
            self.losses.add(what, how, Place::Document);
        }
    }

    fn chars(&mut self, chars: &CharProps) {
        let is_closer = chars.kerning.is_some_and(|from| from > Length::ZERO);
        self.lose(Feature::Kerning, is_closer, What::CharacterFormat, How::Approximated);
    }

    fn paras(&mut self, paras: &ParaProps) {
        let has_lines = paras.borders.is_some_and(|b| b != Borders { room: b.room, ..Borders::default() });
        let has_color = !matches!(paras.background, None | Some(Color::Auto));
        self.lose(Feature::Borders, has_lines || has_color, What::ParagraphFormat, How::Dropped);
        self.lose(Feature::Hyphenation, paras.hyphenation == Some(true), What::ParagraphFormat, How::Dropped);
    }

    /// Counts the room between a paragraph and the one before it, if both ask for some. That one's room below and its style, if it has none
    /// to those of the same style, stand in `last` and are followed by those of this one.
    fn room_between(&mut self, paragraph: &Paragraph, last: &mut (Length, Option<Option<StyleId>>)) {
        let Some(rooms) = &self.rooms else { return };
        let of_style = paragraph.style.and_then(|id| rooms.get(id.0 as usize).copied()).unwrap_or_default();
        let (own, usual) = (room(&paragraph.props), room(self.default_paras));
        let above = own.0.or(of_style.0).or(usual.0).unwrap_or_default();
        let below = own.1.or(of_style.1).or(usual.1).unwrap_or_default();
        let is_joined = own.2.or(of_style.2).or(usual.2) == Some(true);
        let has_none = is_joined && last.1 == Some(paragraph.style);
        let is_more = above > Length::ZERO && last.0 > Length::ZERO && !has_none;
        self.lose(Feature::SharedRoom, is_more, What::ParagraphFormat, How::Approximated);
        *last = (below, is_joined.then_some(paragraph.style));
    }

    fn blocks(&mut self, blocks: &[Block]) -> Result<(), Error> {
        self.depth += 1;
        self.budget.depth(self.depth)?;
        let mut last = (Length::ZERO, None);
        for block in blocks {
            self.budget.work(1)?;
            match block {
                Block::Paragraph(p) => {
                    self.paras(&p.props);
                    self.room_between(p, &mut last);
                    let is_item = p.label.as_ref().is_some_and(|label| label.item.is_some());
                    self.lose(Feature::Lists, is_item, What::List, How::Replaced);
                    self.inlines(&p.inlines)?;
                }
                Block::Table(table) => {
                    last = (Length::ZERO, None);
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
            self.chars(&inline.props);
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

#[cfg(test)]
mod tests {
    use docmeleon_core::Limits;

    use super::*;
    use crate::{Section, Style};

    #[test]
    fn room_that_paragraphs_share() {
        let paras = |above: i64, below: i64, none_between_same| ParaProps {
            above: Some(Length::points(above)),
            below: Some(Length::points(below)),
            none_between_same,
            ..ParaProps::default()
        };
        let in_style =
            |style: u32| Block::Paragraph(Paragraph { style: Some(StyleId(style)), ..Paragraph::default() });
        let style = |paras| Style { paras, ..Style::default() };
        let lost = |styles: &[u32], shared_room: bool, has: &[Feature]| {
            let blocks = styles.iter().map(|&style| in_style(style)).collect();
            let document = Document {
                styles: vec![
                    style(paras(6, 6, None)),
                    style(paras(0, 6, None)),
                    style(paras(6, 6, Some(true))),
                ],
                sections: vec![Section { blocks, ..Section::default() }],
                shared_room,
                ..Document::default()
            };
            let mut losses = Losses::default();
            tell_absent(&document, has, &mut losses, &mut Budget::new(&Limits::default())).unwrap();
            !losses.is_empty()
        };
        assert!(lost(&[0, 0], true, &[]));
        assert!(lost(&[0, 2], true, &[]));
        assert!(!lost(&[0, 0], false, &[]));
        assert!(!lost(&[0, 0], true, &[Feature::SharedRoom]));
        // The second asks for none, or both are of the same style.
        assert!(!lost(&[0, 1, 1], true, &[]));
        assert!(!lost(&[2, 2], true, &[]));
    }
}
