//! What stands on the pages beside the text: other texts, pictures and drawings.

use docmeleon_core::{Error, How, What};
use docmeleon_text::{Block, Inline, InlineKind, Paragraph};

use crate::objects::Kind;
use crate::read::Reader;

impl Reader<'_> {
    /// The object with an id, if nothing else has shown it yet.
    pub(crate) fn find(&mut self, id: u32) -> Option<usize> {
        let index = *self.ids.get(&id)?;
        let is_new = !std::mem::replace(&mut self.is_shown[index], true);
        is_new.then_some(index)
    }

    /// The text of a frame within another text.
    pub(crate) fn within(&mut self, index: usize) -> Result<Vec<Block>, Error> {
        self.depth += 1;
        self.budget.depth(self.depth)?;
        let placed = self.text(&[index])?;
        self.depth -= 1;
        Ok(placed.into_iter().map(|placed| placed.block).collect())
    }

    /// What an object shows, as paragraphs and tables. Its place on the page is lost.
    pub(crate) fn object(&mut self, index: usize) -> Result<Vec<Block>, Error> {
        let objects = self.objects;
        let object = &objects.all[index];
        match object.kind {
            Kind::Picture => {
                let Some(placed) = self.picture(object)? else { return Ok(Vec::new()) };
                self.lose(What::Object, How::Approximated, object.place);
                self.budget.memory(size_of::<Paragraph>() + size_of::<Inline>())?;
                let inlines = vec![Inline::new(InlineKind::Picture(placed))];
                Ok(vec![Block::Paragraph(Paragraph { inlines, ..Paragraph::default() })])
            }
            Kind::Drawing => {
                self.lose(What::Object, How::Dropped, object.place);
                Ok(Vec::new())
            }
            // Those of the text itself are not objects on their own, and a cell stands in a row.
            Kind::Body | Kind::Template | Kind::Notes | Kind::Cell => Ok(Vec::new()),
            Kind::Header | Kind::Footer | Kind::Text => {
                let blocks = self.within(index)?;
                if is_blank(&blocks) {
                    return Ok(Vec::new());
                }
                self.lose(What::Object, How::Approximated, object.place);
                Ok(blocks)
            }
        }
    }
}

/// Whether nothing can be seen of them.
pub(crate) fn is_blank(blocks: &[Block]) -> bool {
    blocks.iter().all(|block| matches!(block, Block::Paragraph(paragraph) if paragraph.is_empty()))
}
