//! Headers and footers.

use docmeleon_core::Length;
use docmeleon_text::{Alignment, Block, ParaProps, Paragraph};

use crate::settings::Edges;

/// A header or a footer.
#[derive(Clone, Debug, Default)]
pub(crate) struct Band {
    /// Which one it is in the file, or 0 for none.
    pub(crate) id: usize,
    pub(crate) lines: Vec<Line>,
}

/// One of its lines.
#[derive(Clone, Debug)]
pub(crate) struct Line {
    pub(crate) paragraph: Paragraph,
    /// Where it begins and ends on the paper.
    pub(crate) edges: Edges,
}

impl Band {
    /// A header has two lines, and so has a footer.
    pub(crate) const LINES: usize = 2;

    /// Whether nothing is in it: that is how the program is told that there are to be no more.
    pub(crate) fn is_blank(&self) -> bool {
        self.lines.iter().all(|line| line.paragraph.inlines.is_empty())
    }

    /// Its text for pages with these edges; with left and right the other way round if they are swapped.
    pub(crate) fn blocks(&self, around: Edges, is_swapped: bool) -> Option<Vec<Block>> {
        if self.is_blank() {
            // A missing band inherits the preceding section's text. An explicit empty band clears it.
            return (self.id != 0).then(Vec::new);
        }
        let mut blocks = Vec::new();
        for Line { paragraph, edges } in &self.lines {
            let mut paragraph = paragraph.clone();
            let alignment = match paragraph.props.alignment {
                Some(Alignment::Right) if is_swapped => None,
                None | Some(Alignment::Left) if is_swapped => Some(Alignment::Right),
                other => other,
            };
            let [left, right] = edges.inside(around);
            paragraph.props = ParaProps { alignment, left, right, ..paragraph.props };
            blocks.push(Block::Paragraph(paragraph));
        }
        Some(blocks)
    }
}

impl Edges {
    /// How far lines with these edges are from others, at the left and at the right, if they are.
    pub(crate) fn inside(self, around: Edges) -> [Option<Length>; 2] {
        [self.left - around.left, around.right - self.right].map(|by| (by != Length::ZERO).then_some(by))
    }
}
