//! Room above and below paragraphs that Word makes up itself, as a browser would (ECMA-376 part 1, 17.3.1.33, and part 4, 14.8.3.21). A
//! document has a length for it, and that depends on what is beside a paragraph: so it is known only when all has been read.

use std::sync::Arc;

use docmeleon_core::{Budget, Error, Length};
use docmeleon_text::{Block, Document, ListId, Own, ParaProps, Paragraph};

/// What a mark is called among what belongs to Word only. None is left when the document is done.
pub const KEY: &str = "automatic room";

/// The room above and below in a file in which two paragraphs share it.
pub const SHARED: Length = Length::points(14);
/// The same in one in which they do not: there each has its own.
const APART: [Length; 2] = [Length::points(5), Length::points(10)];

/// The room above and below, on the sides where it is up to Word.
pub type Rooms = [Option<Length>; 2];

/// Marks what has this of its own as one whose room above or below is up to Word.
pub fn mark(own: &mut Vec<Own>, is_automatic: [bool; 2]) {
    if is_automatic != [false; 2] {
        own.push(Own { format: crate::NAME, key: KEY, data: Arc::from(is_automatic.map(u8::from)) });
    }
}

/// Takes the mark away and says what it was.
fn unmark(own: &mut Vec<Own>) -> Option<[bool; 2]> {
    let at = own.iter().position(|own| own.format == crate::NAME && own.key == KEY)?;
    let mark = own.remove(at).data;
    Some([0, 1].map(|side| mark.get(side) == Some(&1)))
}

/// Gives the paragraphs and styles with a mark their room, once the document has all else. The styles have [`SHARED`] till then. What
/// was marked learns how much there is `now` on each side that is up to Word.
pub fn settle(
    document: &mut Document,
    budget: &mut Budget,
    now: &mut dyn FnMut(&mut Vec<Own>, Rooms),
) -> Result<(), Error> {
    let usual = if document.shared_room { [SHARED; 2] } else { APART };
    for style in &mut document.styles {
        budget.work(1)?;
        let Some(mark) = unmark(&mut style.own) else { continue };
        let own = [&mut style.paras.above, &mut style.paras.below];
        for (own, room) in own.into_iter().zip(of(mark, usual)) {
            *own = own.and(room).or(*own);
        }
        now(&mut style.own, of(mark, usual));
    }
    // They are taken out, so that the document can be asked for its styles while they are changed.
    let mut sections = std::mem::take(&mut document.sections);
    let mut notes = std::mem::take(&mut document.notes);
    let mut settler = Settler { document, usual, of_styles: None, budget, now };
    for (i, section) in sections.iter_mut().enumerate() {
        for bands in [&mut section.headers, &mut section.footers] {
            for band in [&mut bands.other, &mut bands.first, &mut bands.even].into_iter().flatten() {
                settler.blocks(band, true, false)?;
            }
        }
        settler.blocks(&mut section.blocks, i == 0, false)?;
    }
    for note in &mut notes {
        settler.blocks(&mut note.blocks, true, true)?;
    }
    (document.sections, document.notes) = (sections, notes);
    Ok(())
}

/// The room on the sides that have a mark.
fn of(mark: [bool; 2], room: [Length; 2]) -> Rooms {
    [0, 1].map(|side| mark[side].then_some(room[side]))
}

struct Settler<'a> {
    /// Without its text.
    document: &'a Document,
    usual: [Length; 2],
    /// The room that each style comes to, once it is asked for.
    of_styles: Option<Vec<[Option<Length>; 2]>>,
    budget: &'a mut Budget,
    now: &'a mut dyn FnMut(&mut Vec<Own>, Rooms),
}

impl Settler<'_> {
    /// Where two paragraphs share their room, there is none above the first one of a text if it `starts` here, and none below the last one
    /// if it `ends` here. Between two items of a list there never is.
    fn blocks(&mut self, blocks: &mut [Block], starts: bool, ends: bool) -> Result<(), Error> {
        self.budget.work(1 + blocks.len())?;
        for at in 0..blocks.len() {
            let mark = match &mut blocks[at] {
                Block::Paragraph(paragraph) => unmark(&mut paragraph.own),
                Block::Table(table) => {
                    for cell in table.rows.iter_mut().flat_map(|row| &mut row.cells) {
                        self.blocks(&mut cell.blocks, true, true)?;
                    }
                    None
                }
            };
            let Some(mark) = mark else { continue };
            let list = list_of(&blocks[at]);
            let is_with = |other: Option<&Block>| list.is_some() && other.and_then(list_of) == list;
            let is_shared = self.document.shared_room;
            let has_none = [
                is_with(at.checked_sub(1).map(|at| &blocks[at])) || is_shared && starts && at == 0,
                is_with(blocks.get(at + 1)) || is_shared && ends && at + 1 == blocks.len(),
            ];
            let room = [0, 1].map(|side| if has_none[side] { Length::ZERO } else { self.usual[side] });
            if let Block::Paragraph(paragraph) = &mut blocks[at] {
                self.paragraph(paragraph, of(mark, room))?;
            }
        }
        Ok(())
    }

    fn paragraph(&mut self, paragraph: &mut Paragraph, room: Rooms) -> Result<(), Error> {
        let of_styles = match &mut self.of_styles {
            Some(known) => known,
            none => {
                let full = self.document.styles_in_full(self.budget)?;
                none.insert(full.into_iter().map(|(_, paras)| [paras.above, paras.below]).collect())
            }
        };
        let of_style =
            paragraph.style.and_then(|id| of_styles.get(id.0 as usize)).copied().unwrap_or_default();
        let ParaProps { above, below, .. } = self.document.default_paras;
        let own = [&mut paragraph.props.above, &mut paragraph.props.below];
        for ((own, room), under) in
            own.into_iter().zip(room).zip([of_style[0].or(above), of_style[1].or(below)])
        {
            if room.is_some() && own.or(under).unwrap_or_default() != room.unwrap_or_default() {
                *own = room;
            }
        }
        (self.now)(&mut paragraph.own, room);
        Ok(())
    }
}

/// The list that a paragraph is an item of.
fn list_of(block: &Block) -> Option<ListId> {
    match block {
        Block::Paragraph(paragraph) => paragraph.label.as_ref()?.item.map(|item| item.list),
        Block::Table(_) => None,
    }
}
