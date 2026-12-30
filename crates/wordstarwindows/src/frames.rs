//! Frames: everything on a page is in one, the text of the page itself too.

use std::collections::{BTreeMap, HashSet};

use docmeleon_core::{Budget, Error, How, Length, What};
use docmeleon_text::{Block, Inline, InlineKind, Paragraph};

use crate::file::{Group, long, word};
use crate::read::Reader;
use crate::story::{Room, is_empty};
use crate::styles::length;

/// How long the record of a frame is.
const FRAME: usize = 108;
/// The page that the list begins with.
const FIRST: u16 = 1;
/// What a frame may hold beside text.
const PICTURE: u16 = 1;
const TABLE: u16 = 2;
const DRAWING: u16 = 6;
const NOTE: u16 = 5;

/// What names a frame: the item that its page is in, and its place there. The first of an item is the page itself.
type Name = (u16, u16);

/// What a frame is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Kind {
    /// Not there any more.
    #[default]
    Deleted,
    Page,
    /// On a page, or in another frame.
    Beside,
    Below,
    Above,
    Header,
    Footer,
}

/// A frame.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Frame {
    pub(crate) style: u16,
    /// Its left edge, top, right edge and bottom, on its page.
    pub(crate) edges: [u16; 4],
    pub(crate) kind: Kind,
    /// The pages before and after this one.
    before: Name,
    after: Name,
    parent: Name,
    /// The frame that a caption belongs to.
    owner: Name,
    /// The number that the page shows.
    pub(crate) number: u16,
    holds: u16,
    /// The group with its text or its picture.
    pub(crate) group: u16,
    /// Of a table: the groups with the text of its cells, and with its rows and columns.
    pub(crate) cells: u16,
    pub(crate) grid: u16,
    /// Where in the text the page begins.
    pub(crate) start: usize,
}

/// A page with what is on it. The first frame is the page itself.
#[derive(Clone, Debug, Default)]
pub(crate) struct Sheetful {
    item: u16,
    pub(crate) frames: Vec<Frame>,
}

fn name(record: &[u8; FRAME], at: usize) -> Name {
    (word(record, 2 * at), word(record, 2 * at + 2))
}

impl Frame {
    fn parse(record: &[u8; FRAME]) -> Frame {
        let at = |at: usize| word(record, 2 * at);
        Frame {
            style: at(0),
            edges: [1, 2, 3, 4].map(at),
            kind: match at(5) {
                0 => Kind::Deleted,
                1 => Kind::Page,
                4 => Kind::Below,
                5 => Kind::Above,
                8 => Kind::Header,
                9 => Kind::Footer,
                _ => Kind::Beside,
            },
            before: name(record, 12),
            after: name(record, 14),
            parent: name(record, 16),
            owner: name(record, 18),
            number: at(21),
            holds: at(33),
            group: at(34),
            cells: at(35),
            grid: at(43),
            start: long(record, 70) as usize,
        }
    }

    pub(crate) fn width(&self) -> Length {
        length(self.edges[2]) - length(self.edges[0])
    }

    pub(crate) fn height(&self) -> Length {
        length(self.edges[3]) - length(self.edges[1])
    }
}

/// The pages in their order, and whether one of them names another that is not there.
pub(crate) fn pages(group: Option<&Group<'_>>, budget: &mut Budget) -> Result<(Vec<Sheetful>, bool), Error> {
    let mut all: BTreeMap<u16, Sheetful> = BTreeMap::new();
    for (item, data) in group.into_iter().flat_map(Group::items) {
        budget.work(1 + data.data.len())?;
        // Tables have pages of their own, which none of the document's names.
        let (records, []) = data.data.as_chunks::<FRAME>() else { continue };
        budget.memory(size_of::<(u16, Sheetful)>() + records.len() * size_of::<Frame>())?;
        let frames: Vec<Frame> = records.iter().map(Frame::parse).collect();
        if frames.first().is_some_and(|page| page.kind == Kind::Page) {
            all.insert(item, Sheetful { item, frames });
        }
    }
    let Some(mut at) = all.get(&FIRST).or_else(|| all.values().next()).map(|page| page.item) else {
        return Ok((Vec::new(), true));
    };
    let is_there = |(item, frame): Name| frame == 0 && item != 0;
    // Back to the first page. A circle ends where it closes.
    let mut seen = HashSet::from([at]);
    while let Some(before) = Some(all[&at].frames[0].before).filter(|&name| is_there(name)) {
        if !all.contains_key(&before.0) || !seen.insert(before.0) {
            break;
        }
        at = before.0;
    }
    let mut pages = Vec::new();
    let mut is_whole = true;
    let mut next = Some(at);
    while let Some(item) = next {
        let Some(page) = all.remove(&item) else {
            is_whole = false;
            break;
        };
        next = Some(page.frames[0].after).filter(|&name| is_there(name)).map(|(item, _)| item);
        pages.push(page);
    }
    Ok((pages, is_whole))
}

impl Sheetful {
    /// The frames that stand by themselves on the page, from the top: those of its upper half, and the others.
    pub(crate) fn beside(&self) -> (Vec<usize>, Vec<usize>) {
        let height = u32::from(self.frames[0].edges[3]);
        let mut beside: Vec<usize> = (1..self.frames.len()).filter(|&at| self.is_by_itself(at)).collect();
        self.sort(&mut beside);
        beside.into_iter().partition(|&at| {
            let [_, top, _, bottom] = self.frames[at].edges.map(u32::from);
            top + bottom <= height
        })
    }

    fn is_by_itself(&self, at: usize) -> bool {
        let frame = &self.frames[at];
        match frame.kind {
            Kind::Beside => !self.has(frame.parent),
            Kind::Above | Kind::Below => !self.has(frame.owner),
            _ => false,
        }
    }

    /// Whether a frame with this name stands on the page and is still there.
    fn has(&self, (item, at): Name) -> bool {
        let named = self.frames.get(usize::from(at)).filter(|_| item == self.item && at != 0);
        named.is_some_and(|frame| frame.kind != Kind::Deleted)
    }

    fn sort(&self, frames: &mut [usize]) {
        frames.sort_by_key(|&at| {
            let [left, top, ..] = self.frames[at].edges;
            (top, left, at)
        });
    }

    fn name(&self, at: usize) -> Name {
        (self.item, at as u16)
    }
}

impl Reader<'_> {
    /// What stands in a frame, with what is in it and its captions. Each frame comes only once. `edge` is where the text of the
    /// page begins at the left.
    pub(crate) fn frame(
        &mut self,
        page: &Sheetful,
        at: usize,
        edge: Length,
        depth: usize,
    ) -> Result<Vec<Block>, Error> {
        self.budget.depth(depth)?;
        self.budget.work(page.frames.len())?;
        if !self.shown.insert(page.name(at)) {
            return Ok(Vec::new());
        }
        let (mut inner, mut above, mut below) = (Vec::new(), Vec::new(), Vec::new());
        for (other, frame) in page.frames.iter().enumerate().skip(1) {
            match frame.kind {
                Kind::Above if frame.owner == page.name(at) => above.push(other),
                Kind::Below if frame.owner == page.name(at) => below.push(other),
                Kind::Beside if frame.parent == page.name(at) => inner.push(other),
                _ => {}
            }
        }
        page.sort(&mut inner);
        let mut blocks = Vec::new();
        for caption in above {
            blocks.extend(self.frame(page, caption, edge, depth + 1)?);
        }
        blocks.extend(self.inside(&page.frames[at], edge)?);
        for other in inner.into_iter().chain(below) {
            blocks.extend(self.frame(page, other, edge, depth + 1)?);
        }
        Ok(blocks)
    }

    /// What stands in a frame itself.
    fn inside(&mut self, frame: &Frame, edge: Length) -> Result<Vec<Block>, Error> {
        let style = self.sheet.frame(frame.style).unwrap_or_default();
        let is_band = matches!(frame.kind, Kind::Header | Kind::Footer);
        let what = if is_band { What::Header } else { What::Object };
        match frame.holds {
            PICTURE => {
                let pictures = self.picture(frame, &style)?;
                let mut blocks = Vec::new();
                for picture in pictures {
                    self.budget.memory(size_of::<Block>() + size_of::<Inline>())?;
                    let inlines = vec![Inline::new(InlineKind::Picture(picture))];
                    blocks.push(Block::Paragraph(Paragraph { inlines, ..Paragraph::default() }));
                    // It stood where the page had it.
                    self.lose(What::Picture, How::Approximated);
                }
                return Ok(blocks);
            }
            TABLE => {
                let left = length(frame.edges[0]) + style.margins.left - edge;
                let blocks = self.table(frame, left.max(Length::ZERO))?;
                if !blocks.is_empty() {
                    self.lose(What::Table, How::Approximated);
                }
                return Ok(blocks);
            }
            DRAWING => {
                self.lose(What::Object, How::Dropped);
                return Ok(Vec::new());
            }
            NOTE => self.lose(What::Note, How::Approximated),
            _ => {}
        }
        // A text goes on in the frames that are linked to its first one, and stands there as a whole.
        let text = if frame.group == 0 || !self.told.insert(frame.group) {
            Vec::new()
        } else {
            self.text_of(frame.group)?
        };
        let inset = if is_band {
            let right = self.paper_width - length(frame.edges[2]) + style.margins.right;
            [length(frame.edges[0]) + style.margins.left - edge, right - self.right_edge]
        } else {
            [Length::ZERO; 2]
        };
        // What is no more than the program rounds is no difference.
        let inset = inset.map(|n| if n.smallest().abs() <= length(1).smallest() { Length::ZERO } else { n });
        let pieces = self.story(&text, Room { is_of_pages: false, inset })?;
        let blocks: Vec<Block> = pieces.into_iter().map(|piece| Block::Paragraph(piece.paragraph)).collect();
        if is_empty(&blocks) {
            if style.is_drawn {
                self.lose(what, How::Dropped);
            }
            return Ok(Vec::new());
        }
        if !is_band || style.is_drawn {
            self.lose(what, How::Approximated);
        }
        Ok(blocks)
    }
}
