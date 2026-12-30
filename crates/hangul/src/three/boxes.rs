//! Tables, boxes, equations and pictures of version 3: all of them stand in the text as one letter.

use docmeleon_core::{Color, Error, How, Length, What};
use docmeleon_text::{
    Alignment, Border, BorderKind, Cell, InlineKind, PlacedPicture, Sides, Table, VerticalAlign,
};

use super::looks::{ground, units};
use super::read::{Reading, Where, address, sides, texts};
use super::{Control, LINK, Para, inner};
use crate::bytes::{byte, long, short, word};
use crate::flow::{Flow, Piece};
use crate::grid::{self, Placed};
use crate::kit::{Frame, Stand};
use crate::looks::LookId;
use crate::signs;

/// How long what a table has for each cell is.
const CELL: usize = 27;
/// Lines of a grid that are nearer than this are one: a third of a millimetre.
const NEAR: u16 = 20;
/// The box is a link.
const IS_LINK: u16 = 1 << 4;

/// What stands in a box.
const TABLE: u16 = 0;
const EQUATION: u16 = 2;

impl<'a> Reading<'a> {
    /// A table, a box with text, an equation or a button.
    pub(super) fn table(
        &mut self,
        control: &Control<'a>,
        para: &Para<'a>,
        place: Where,
        flow: &mut Flow,
    ) -> Result<(), Error> {
        let head = control.data;
        let kind = word(head, 78);
        let link = if word(head, 14) & IS_LINK != 0 { self.next_link() } else { None };
        let (captions, texts) = match control.lists.split_last() {
            Some((captions, texts)) if texts.len() == control.more.len() / CELL => {
                (captions.as_slice(), texts)
            }
            // The file ends in it.
            _ => (Default::default(), control.lists.as_slice()),
        };
        if kind != TABLE && texts.len() == 1 {
            let cell = control.more;
            let is_one = texts[0].len() == 1 && byte(head, 8) == 0;
            let is_alone = para.parts.len() <= 2
                && para.parts.iter().all(|part| match part {
                    super::Part::Text(_, codes) => codes.len() <= 2,
                    super::Part::Control(other) => std::ptr::eq(&raw const **other, control),
                });
            let has_lines = cell.iter().skip(20).take(4).any(|&line| line != 0);
            if is_one && (link.is_some() || kind == EQUATION || !is_alone || !has_lines) {
                // A line of text in the line: a button, a link, or an equation as it was typed.
                self.depth += 1;
                self.kit.budget.depth(self.depth)?;
                let contents = self.contents(&texts[0][0], place)?;
                self.depth -= 1;
                self.kit.lose_unless(link.is_some() && !has_lines, What::Object, How::Approximated);
                if let Some(link) = &link {
                    flow.open_link(address(link), &mut self.kit.budget)?;
                }
                flow.append(contents.pieces, &mut self.kit.budget)?;
                if link.is_some() {
                    flow.close_link(&mut self.kit.budget)?;
                }
                return self.caption(captions, flow);
            }
        }
        self.kit.lose_unless(link.is_none(), What::Field, How::Dropped);
        let stand = self.stand(head, para);
        let mut cells = Vec::new();
        for (cell, text) in control.more.as_chunks::<CELL>().0.iter().zip(texts) {
            self.kit.budget.memory(2 * size_of::<Placed>())?;
            let blocks = self.nested(text, Where::Inside)?;
            let across = [word(cell, 4), word(cell, 4).saturating_add(word(cell, 8))];
            let down = [word(cell, 6), word(cell, 6).saturating_add(word(cell, 10))];
            // A line through it from corner to corner.
            self.kit.lose_unless(byte(cell, 25) == 0, What::Table, How::Approximated);
            cells.push(Placed {
                columns: across.map(u32::from),
                rows: down.map(u32::from),
                width: units(word(cell, 8)),
                height: units(word(cell, 10)),
                padding: None,
                is_heading: false,
                cell: Cell {
                    borders: borders(cell),
                    fill: ground(byte(cell, 24), word(cell, 2) as u8),
                    align: if byte(cell, 19) == 0 { VerticalAlign::Top } else { VerticalAlign::Middle },
                    blocks,
                    ..Cell::default()
                },
            });
        }
        let padding = sides(head, 34);
        if kind != TABLE && cells.len() == 1 {
            self.kit.lose(What::Object, How::Approximated);
            let Placed { width, height, cell, .. } = cells.remove(0);
            let Cell { borders, fill, blocks, .. } = cell;
            let frame = Frame { width, height, borders, fill, padding };
            let blocks = self.kit.boxed(blocks, frame, stand)?;
            flow.piece(Piece::Blocks(blocks), &mut self.kit.budget)?;
            return self.caption(captions, flow);
        }
        snap(&mut cells);
        let made = grid::rows(cells, padding, &mut self.kit.budget)?;
        self.kit.lose_unless(made.is_same, What::Table, How::Approximated);
        let mut rows = made.rows;
        for row in &mut rows {
            (row.alignment, row.left) = (stand.alignment, stand.left);
        }
        if !rows.is_empty() {
            let table = docmeleon_text::Block::Table(Table { rows });
            flow.piece(Piece::Blocks(vec![table]), &mut self.kit.budget)?;
        }
        self.caption(captions, flow)
    }

    fn next_link(&mut self) -> Option<&'a [u8]> {
        let link = self.links.get(self.next_link).copied();
        self.next_link += 1;
        link.filter(|link| !address(link).is_empty())
    }

    /// Where a box stands: as a letter where its paragraph is, or somewhere on the page.
    fn stand(&self, head: &[u8], para: &Para<'_>) -> Stand {
        let props = super::looks::paras(para.paras, Length::ZERO);
        let alignment = props.alignment.unwrap_or_default();
        let at = |left: Length| Stand { alignment: Alignment::Left, left };
        match (byte(head, 8), short(head, 10)) {
            (0, _) if matches!(alignment, Alignment::Left | Alignment::Justify) => {
                at(props.left.unwrap_or_default())
            }
            (0, _) => Stand { alignment, left: Length::ZERO },
            (_, -2) => Stand { alignment: Alignment::Right, left: Length::ZERO },
            (_, -3) => Stand { alignment: Alignment::Center, left: Length::ZERO },
            (1 | 2, left @ 1..) => at(units(left.cast_unsigned())),
            _ => at(Length::ZERO),
        }
    }

    /// The text that belongs to a box comes behind it.
    fn caption(&mut self, list: &[Para<'a>], flow: &mut Flow) -> Result<(), Error> {
        if list.is_empty() {
            return Ok(());
        }
        let blocks = self.nested(list, Where::Inside)?;
        flow.piece(Piece::Blocks(blocks), &mut self.kit.budget)
    }

    /// A picture, a drawing or an object of another program.
    pub(super) fn picture(
        &mut self,
        control: &Control<'a>,
        look: LookId,
        flow: &mut Flow,
    ) -> Result<(), Error> {
        let head = control.data;
        // Before version 3 there were only pictures in files of their own.
        match if self.is_early { 0 } else { byte(head, 74) } {
            2 => {
                let id = self.picture_of(&file_name(head.get(83..).unwrap_or_default()))?;
                if let Some(picture) = id {
                    let size = |at: usize| Some(units(word(head, at))).filter(|size| *size > Length::ZERO);
                    let placed =
                        PlacedPicture { width: size(42), height: size(44), ..PlacedPicture::new(picture) };
                    let is_as_letter = byte(head, 8) == 0;
                    let is_whole = long(head, 75) == 0;
                    self.kit.lose_unless(is_as_letter && is_whole, What::Picture, How::Approximated);
                    let link = control.more.get(4..4 + LINK).filter(|link| !address(link).is_empty());
                    if let Some(link) = link.filter(|_| word(control.more, 0) == 0x269) {
                        flow.open_link(address(link), &mut self.kit.budget)?;
                        flow.add(InlineKind::Picture(placed), look, &mut self.kit.budget)?;
                        flow.close_link(&mut self.kit.budget)?;
                    } else {
                        flow.add(InlineKind::Picture(placed), look, &mut self.kit.budget)?;
                    }
                }
            }
            3 => self.drawing(control.more, flow)?,
            // An object of another program, or a picture in a file of its own.
            1 => self.kit.lose(What::Object, How::Dropped),
            _ => self.kit.lose(What::Picture, How::Dropped),
        }
        self.caption(control.lists.first().map(Vec::as_slice).unwrap_or_default(), flow)
    }

    /// The picture in the file that has a name.
    fn picture_of(&mut self, name: &str) -> Result<Option<docmeleon_text::PictureId>, Error> {
        let Some(&at) = self.pictures.get(&name.to_lowercase()) else {
            self.kit.lose(What::Picture, How::Dropped);
            return Ok(None);
        };
        if let Some(&id) = self.taken.get(&at) {
            self.kit.lose_unless(id.is_some(), What::Picture, How::Dropped);
            return Ok(id);
        }
        let (_, data) = self.files[at];
        self.kit.budget.work(data.len())?;
        let id = self.kit.picture(data, name)?;
        self.taken.insert(at, id);
        Ok(id)
    }

    /// Of a drawing only the text is kept.
    fn drawing(&mut self, data: &'a [u8], flow: &mut Flow) -> Result<(), Error> {
        self.kit.budget.work(data.len())?;
        let mut has_text = false;
        let (texts, is_whole) = texts(data);
        self.kit.lose_unless(is_whole, What::Damage, How::Dropped);
        for text in texts {
            let (list, is_whole) = inner(text, self.is_early, self.depth + 1, &mut self.kit.budget)?;
            self.kit.lose_unless(is_whole, What::Damage, How::Dropped);
            if list.is_empty() {
                continue;
            }
            has_text = true;
            let blocks = self.nested(&list, Where::Inside)?;
            flow.piece(Piece::Blocks(blocks), &mut self.kit.budget)?;
        }
        self.kit.lose(What::Object, if has_text { How::Approximated } else { How::Dropped });
        Ok(())
    }
}

/// The name of a picture without the folder that it was in.
fn file_name(bytes: &[u8]) -> String {
    let name = signs::text(bytes);
    name.rsplit(['\\', '/']).next().unwrap_or_default().to_owned()
}

/// The lines around a cell: left, right, above, below.
fn borders(cell: &[u8]) -> Sides<Option<Border>> {
    let side = |n: usize| {
        let (kind, tenths) = match byte(cell, 20 + n) {
            0 => return None,
            2 => (BorderKind::Single, 15),
            3 => (BorderKind::Dotted, 5),
            4 => (BorderKind::Double, 5),
            _ => (BorderKind::Single, 5),
        };
        Some(Border { kind, width: Length::points(tenths).scaled(1, 10), color: Color::Auto })
    };
    Sides { left: side(0), right: side(1), top: side(2), bottom: side(3) }
}

/// Lines of the grid that are nearly at the same place are the same: cells are often a unit or two off.
fn snap(cells: &mut [Placed]) {
    let along = |cells: &mut [Placed], of: fn(&mut Placed) -> &mut [u32; 2]| {
        let mut lines: Vec<u32> = cells.iter_mut().flat_map(|cell| *of(cell)).collect();
        lines.sort_unstable();
        lines.dedup();
        let mut kept: Vec<(u32, u32)> = Vec::with_capacity(lines.len());
        for line in lines {
            let first = kept.last().map(|last| last.1).filter(|first| line - first < NEAR.into());
            kept.push((line, first.unwrap_or(line)));
        }
        for cell in cells {
            for line in of(cell) {
                if let Ok(at) = kept.binary_search_by_key(line, |kept| kept.0) {
                    *line = kept[at].1;
                }
            }
        }
    };
    along(cells, |cell| &mut cell.columns);
    along(cells, |cell| &mut cell.rows);
}
