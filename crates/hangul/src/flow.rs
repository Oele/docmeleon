//! A paragraph in the making. In these files tables and boxes stand in the line, like letters; in a document they are between
//! paragraphs, so that one paragraph can become several blocks.

use docmeleon_core::{Budget, Error};
use docmeleon_text::{Block, CharProps, Field, FieldKind, Inline, InlineKind, Paragraph};

use crate::looks::LookId;

/// A part of a paragraph.
#[derive(Debug)]
pub(crate) enum Piece {
    /// Something in the line.
    Inline(InlineKind, LookId),
    /// A link, and what it shows.
    Link(String, Vec<Piece>),
    /// What has to stand between paragraphs.
    Blocks(Vec<Block>),
}

/// Takes what is in a paragraph, from the first letter on.
#[derive(Debug, Default)]
pub(crate) struct Flow {
    pieces: Vec<Piece>,
    text: String,
    look: LookId,
    /// The link that is open, with what stood before it.
    link: Option<(String, Vec<Piece>)>,
}

impl Flow {
    pub(crate) fn letter(&mut self, letter: char, look: LookId, budget: &mut Budget) -> Result<(), Error> {
        if look != self.look || self.text.is_empty() {
            self.end_text(budget)?;
            self.look = look;
        }
        self.text.push(letter);
        Ok(())
    }

    pub(crate) fn text(&mut self, text: &str, look: LookId, budget: &mut Budget) -> Result<(), Error> {
        budget.memory(text.len())?;
        text.chars().try_for_each(|letter| self.letter(letter, look, budget))
    }

    pub(crate) fn add(&mut self, kind: InlineKind, look: LookId, budget: &mut Budget) -> Result<(), Error> {
        self.piece(Piece::Inline(kind, look), budget)
    }

    pub(crate) fn piece(&mut self, piece: Piece, budget: &mut Budget) -> Result<(), Error> {
        self.end_text(budget)?;
        budget.memory(2 * size_of::<Inline>())?;
        self.pieces.push(piece);
        Ok(())
    }

    /// Puts all of these behind what there is. A link in a link becomes a part of it.
    pub(crate) fn append(&mut self, pieces: Vec<Piece>, budget: &mut Budget) -> Result<(), Error> {
        for piece in pieces {
            match piece {
                Piece::Link(_, shown) if self.link.is_some() => {
                    shown.into_iter().try_for_each(|piece| self.piece(piece, budget))?;
                }
                piece => self.piece(piece, budget)?,
            }
        }
        Ok(())
    }

    fn end_text(&mut self, budget: &mut Budget) -> Result<(), Error> {
        if !self.text.is_empty() {
            budget.memory(2 * size_of::<Inline>())?;
            self.pieces.push(Piece::Inline(InlineKind::Text(std::mem::take(&mut self.text)), self.look));
        }
        Ok(())
    }

    /// What comes now is what a link shows. One that is open ends.
    pub(crate) fn open_link(&mut self, to: String, budget: &mut Budget) -> Result<(), Error> {
        self.close_link(budget)?;
        self.link = Some((to, std::mem::take(&mut self.pieces)));
        Ok(())
    }

    /// The link ends here. A table cannot be in it: then it goes on behind that.
    pub(crate) fn close_link(&mut self, budget: &mut Budget) -> Result<(), Error> {
        self.end_text(budget)?;
        let Some((to, before)) = self.link.take() else { return Ok(()) };
        let mut shown = Vec::new();
        for piece in std::mem::replace(&mut self.pieces, before) {
            if matches!(piece, Piece::Blocks(_)) {
                self.end_part(&to, &mut shown, budget)?;
                self.pieces.push(piece);
            } else {
                shown.push(piece);
            }
        }
        self.end_part(&to, &mut shown, budget)
    }

    fn end_part(&mut self, to: &str, shown: &mut Vec<Piece>, budget: &mut Budget) -> Result<(), Error> {
        if !shown.is_empty() {
            budget.memory(to.len() + 2 * size_of::<Inline>())?;
            self.pieces.push(Piece::Link(to.to_owned(), std::mem::take(shown)));
        }
        Ok(())
    }

    /// Whether nothing is in it so far.
    pub(crate) fn is_empty(&self) -> bool {
        self.pieces.is_empty() && self.text.is_empty() && self.link.is_none()
    }

    /// All of it.
    pub(crate) fn finish(mut self, budget: &mut Budget) -> Result<Vec<Piece>, Error> {
        self.close_link(budget)?;
        Ok(self.pieces)
    }
}

/// Whether there is something in these that shows.
pub(crate) fn shows(pieces: &[Piece]) -> bool {
    pieces.iter().any(|piece| !matches!(piece, Piece::Inline(InlineKind::Bookmark(_), _)))
}

/// Makes blocks of a paragraph that has everything but what is in it. `chars` gives what a look says beyond the paragraph's style.
pub(crate) fn blocks(
    mut paragraph: Paragraph,
    pieces: Vec<Piece>,
    chars: &mut impl FnMut(LookId) -> CharProps,
    budget: &mut Budget,
    out: &mut Vec<Block>,
) -> Result<(), Error> {
    let mut line = Vec::new();
    let mut is_split = false;
    let mut starts_page = paragraph.props.page_break_before.take();
    for piece in pieces {
        let Piece::Blocks(mut blocks) = piece else {
            line.push(piece);
            continue;
        };
        if blocks.is_empty() {
            continue;
        }
        if shows(&line) || paragraph.label.is_some() {
            budget.memory(2 * size_of::<Block>())?;
            let mut before = paragraph.clone();
            paragraph.label = None;
            before.props.page_break_before = starts_page.take();
            before.inlines = inlines(std::mem::take(&mut line), chars);
            out.push(Block::Paragraph(before));
        }
        if starts_page.take().is_some() {
            start_page(&mut blocks);
        }
        out.append(&mut blocks);
        is_split = true;
    }
    if !is_split || !line.is_empty() {
        budget.memory(2 * size_of::<Block>())?;
        paragraph.props.page_break_before = starts_page;
        paragraph.inlines = inlines(line, chars);
        out.push(Block::Paragraph(paragraph));
    }
    Ok(())
}

/// Lets the first paragraph in these start a page.
fn start_page(blocks: &mut [Block]) {
    let mut first = blocks.first_mut();
    while let Some(block) = first {
        match block {
            Block::Paragraph(paragraph) => {
                paragraph.props.page_break_before = Some(true);
                return;
            }
            Block::Table(table) => {
                let cell = table.rows.first_mut().and_then(|row| row.cells.first_mut());
                first = cell.and_then(|cell| cell.blocks.first_mut());
            }
        }
    }
}

fn inlines(pieces: Vec<Piece>, chars: &mut impl FnMut(LookId) -> CharProps) -> Vec<Inline> {
    let inline = |piece| match piece {
        Piece::Inline(kind, look) => Some(Inline { props: chars(look), ..Inline::new(kind) }),
        Piece::Link(to, shown) => {
            let result = inlines(shown, chars);
            Some(Inline::new(InlineKind::Field(Field { kind: FieldKind::Link(to), result })))
        }
        Piece::Blocks(_) => None,
    };
    pieces.into_iter().filter_map(inline).collect()
}
