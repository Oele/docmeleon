//! What stands in frames: pictures, texts and tables.

use std::collections::HashSet;
use std::sync::Arc;

use docmeleon_core::{Error, How, Length, What};
use docmeleon_text::{
    Block, Border, BorderKind, Cell as TableCell, CellJoin, Inline, InlineKind, Paragraph, Picture,
    PictureId, PictureKind, PlacedPicture, Row, RowHeight, Sides, Table,
};

use super::Reader;
use crate::file::{Content, Kind, Set, Version};
use crate::group::{Cell, Frame, Painting, Place};
use crate::text::Text;

/// What a frame has for the document.
pub(super) enum Object {
    Picture(PlacedPicture),
    Blocks(Vec<Block>),
}

/// How many parts of a place a point has.
const PARTS: i64 = 256;

/// How far that many parts are.
fn length(parts: i32) -> Length {
    Length::points(parts.into()).scaled(1, PARTS)
}

impl Place {
    fn size(&self) -> [Length; 2] {
        [length(self.right.saturating_sub(self.left)), length(self.bottom.saturating_sub(self.top))]
    }
}

impl<'a> Reader<'a> {
    /// What stands on the pages, each with the character that it is next to, in the order of those.
    pub(super) fn objects_of_pages(&mut self, text: &'a Text<'a>) -> Result<Vec<(u32, Vec<Block>)>, Error> {
        let parts = self.parts;
        let mut placed: Vec<(u32, Vec<Block>)> = Vec::new();
        for set in &parts.sets {
            let Content::Frames(frames) = &set.content else { continue };
            // One of them is the page itself.
            if frames.iter().all(|frame| frame.flags & Frame::IS_PAGE == 0) || !self.shown.insert(set.number)
            {
                continue;
            }
            for frame in frames.iter().filter(|frame| frame.flags & Frame::IS_PAGE == 0) {
                let mut objects = Vec::new();
                self.object(frame, set.number, 1, &mut objects)?;
                for object in objects {
                    self.budget.memory(size_of::<(u32, Vec<Block>)>())?;
                    let (what, blocks) = match object {
                        Object::Picture(picture) => {
                            let mut paragraph = Paragraph::default();
                            paragraph.inlines.push(Inline::new(InlineKind::Picture(picture)));
                            (What::Picture, vec![Block::Paragraph(paragraph)])
                        }
                        Object::Blocks(blocks) => (What::Object, blocks),
                    };
                    self.lose_of_document(what, How::Approximated);
                    let at = self.character_at(&frame.place, text)?;
                    placed.push((at, blocks));
                }
            }
        }
        placed.sort_by_key(|placed| placed.0);
        Ok(placed)
    }

    /// The character that is about where a place on the pages is, which stand below each other.
    fn character_at(&mut self, place: &Place, text: &Text<'_>) -> Result<u32, Error> {
        let page = &self.parts.page;
        let [top, left, bottom, right] = page.margins.map(i64::from);
        let high = (i64::from(page.height) - top - bottom).max(1);
        let wide = (i64::from(page.width) - left - right).max(1);
        let old_count = if self.version == Version::Two { page.columns.0 } else { 1 };
        let down = i64::from(place.top).max(0) / PARTS;
        let across = i64::from(place.left).clamp(0, wide * PARTS) / PARTS;
        let end = text.text.len() as u32;
        self.budget.work(text.columns.len() + text.sections.len())?;
        let mut sections = text.sections.iter().peekable();
        let mut count = usize::from(old_count);
        // Where the columns that stand beside each other start, on their page and with the pages before it.
        let (mut on_page, mut pages) = (0, 0);
        let mut at = 0;
        while let Some(first) = text.columns.get(at) {
            while let Some(section) = sections.next_if(|section| section.from <= first.from) {
                count = section.columns.into();
            }
            // Those of the next section stand below these, also if there are fewer.
            let limit = sections.peek().map_or(end, |next| next.from);
            let beside = text.columns[at..].iter().take(count.clamp(1, 9));
            let beside = beside.take_while(|column| column.from == first.from || column.from < limit).count();
            let height = i64::from(first.height);
            if on_page > 0 && on_page + height > high {
                (on_page, pages) = (0, pages + high);
            }
            let starts = pages + on_page;
            if down < starts + height || at + beside >= text.columns.len() {
                let number = across as usize * count.clamp(1, 9) / wide as usize;
                let number = at + number.min(beside - 1);
                let column = &text.columns[number];
                let to = text.columns.get(number + 1).map_or(end, |next| next.from);
                let len = i64::from(to.saturating_sub(column.from));
                let used = i64::from(column.used).max(1);
                return Ok(column.from + (len * (down - starts).clamp(0, used) / used) as u32);
            }
            on_page += height;
            at += beside;
        }
        Ok(end)
    }

    /// What there is in a data set of frames.
    pub(super) fn objects_of(&mut self, set: u16, depth: usize) -> Result<Vec<Object>, Error> {
        self.budget.depth(depth)?;
        let mut out = Vec::new();
        let Some(Content::Frames(frames)) = self.sets.get(&set).copied() else {
            self.lose(What::Object, How::Dropped);
            return Ok(out);
        };
        if self.shown.insert(set) {
            for frame in frames {
                self.object(frame, set, depth, &mut out)?;
            }
        }
        Ok(out)
    }

    /// Adds what a frame has, which is in this data set.
    fn object(
        &mut self,
        frame: &Frame<'a>,
        within: u16,
        depth: usize,
        out: &mut Vec<Object>,
    ) -> Result<(), Error> {
        self.budget.work(1)?;
        self.budget.memory(size_of::<Object>())?;
        if frame.kind == Frame::PICTURE {
            match frame.picture {
                Some(data) => {
                    self.budget.memory(data.len())?;
                    let picture = self.picture(PictureKind::Pict, data.into())?;
                    let [width, height] = frame.place.size();
                    out.push(Object::Picture(placed(picture, width, height)));
                }
                None => self.lose(What::Picture, How::Dropped),
            }
            return Ok(());
        }
        let set = match frame.kind {
            Frame::SET => Some(frame.set),
            Frame::TURNED => self.turned(within)?,
            _ => None,
        };
        let content = set.and_then(|set| Some((set, self.sets.get(&set).copied()?)));
        match content {
            Some((set, Content::Frames(_))) => out.extend(self.objects_of(set, depth + 1)?),
            // The next frame that a text goes on in has nothing of its own.
            Some((set, Content::Text(text))) => {
                if self.shown.insert(set) {
                    out.push(Object::Blocks(self.flow(text, depth + 1)?));
                }
            }
            Some((_, Content::Painting(painting))) => out.push(self.painting(painting, frame)?),
            Some((set, Content::Table(cells))) => {
                if self.shown.insert(set) && !cells.is_empty() {
                    let table = self.table(cells, depth + 1)?;
                    out.push(Object::Blocks(vec![Block::Table(table)]));
                }
            }
            // Lines and other shapes, and spreadsheets.
            _ => self.lose(What::Object, How::Dropped),
        }
        Ok(())
    }

    /// The text of a data set of frames that none of them says it shows.
    fn turned(&mut self, within: u16) -> Result<Option<u16>, Error> {
        let Some(Content::Frames(frames)) = self.sets.get(&within).copied() else { return Ok(None) };
        let sets = &self.parts.sets;
        self.budget.work(sets.len() + frames.len())?;
        let known: HashSet<u16> = frames.iter().map(|frame| frame.set).collect();
        let is_it = |set: &&Set<'_>| {
            set.kind == Kind::Text
                && set.parent == within
                && !known.contains(&set.number)
                && !self.shown.contains(&set.number)
        };
        Ok(sets.iter().find(is_it).map(|set| set.number))
    }

    fn picture(&mut self, kind: PictureKind, data: Arc<[u8]>) -> Result<PictureId, Error> {
        self.budget.memory(size_of::<Picture>())?;
        let id = PictureId(self.document.pictures.len() as u32);
        self.document.pictures.push(Picture { kind, data });
        Ok(id)
    }

    /// The part of a painted picture that its frame shows.
    fn painting(&mut self, painting: &Painting<'_>, frame: &Frame<'_>) -> Result<Object, Error> {
        let dots = |from: i32, to: i32, all: u16| {
            u16::try_from(to.saturating_sub(from) / PARTS as i32)
                .ok()
                .filter(|&n| n > 0)
                .map_or(all, |n| n.min(all))
        };
        let width = dots(frame.place.left, frame.place.right, painting.width);
        let height = dots(frame.place.top, frame.place.bottom, painting.height);
        let len = painting.dib_len(width, height);
        self.budget.work(len)?;
        self.budget.memory(len)?;
        let picture = self.picture(PictureKind::Dib, painting.to_dib(width, height).into())?;
        let [width, height] = [width, height].map(|n| Length::points(n.into()));
        Ok(Object::Picture(placed(picture, width, height)))
    }

    /// A table: a row for each height at which a cell starts.
    fn table(&mut self, cells: &[Cell], depth: usize) -> Result<Table, Error> {
        let mut tops: Vec<i32> = cells.iter().map(|cell| cell.place.top).collect();
        tops.sort_unstable();
        tops.dedup();
        self.budget.work(tops.len().saturating_mul(cells.len()))?;
        let mut order: Vec<&Cell> = cells.iter().collect();
        order.sort_by_key(|cell| cell.place.left);
        let mut table = Table::default();
        let bottom = cells.iter().map(|cell| cell.place.bottom).max().unwrap_or(0);
        for (number, &top) in tops.iter().enumerate() {
            let next = tops.get(number + 1).copied().unwrap_or(bottom);
            let height = length(next.saturating_sub(top));
            let mut row = Row {
                height: RowHeight::AtLeast(height),
                padding: Sides::beside(Length::points(3)),
                ..Row::default()
            };
            for cell in order.iter().filter(|cell| cell.place.top <= top && top < cell.place.bottom) {
                self.budget.memory(size_of::<TableCell>())?;
                let starts = cell.place.top == top;
                let line =
                    Some(Border { kind: BorderKind::Single, width: Length::points(1), ..Border::default() });
                let mut out = TableCell {
                    width: cell.place.size()[0],
                    borders: Sides { top: line, right: line, bottom: line, left: line },
                    join: match (starts, cell.place.bottom > next) {
                        (false, _) => CellJoin::WithAbove,
                        (true, true) => CellJoin::First,
                        (true, false) => CellJoin::None,
                    },
                    ..TableCell::default()
                };
                if let Some(Content::Text(text)) = self.sets.get(&cell.set).copied()
                    && starts
                    && self.shown.insert(cell.set)
                {
                    out.blocks = self.flow(text, depth + 1)?;
                }
                if out.blocks.is_empty() {
                    out.blocks.push(Block::Paragraph(Paragraph::default()));
                }
                row.cells.push(out);
            }
            table.rows.push(row);
        }
        self.lose(What::Table, How::Approximated);
        Ok(table)
    }
}

fn placed(picture: PictureId, width: Length, height: Length) -> PlacedPicture {
    let known = |length: Length| Some(length).filter(|length| *length > Length::ZERO);
    PlacedPicture { width: known(width), height: known(height), ..PlacedPicture::new(picture) }
}
