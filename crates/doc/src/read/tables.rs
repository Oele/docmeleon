//! Tables ([MS-DOC] 2.4.3 to 2.4.5 and 2.6.3): where their cells stand, and the lines, colours and looks that these get from the
//! table's style, from the row and from what they say themselves.
//!
//! The file says all of this of a row, at the mark behind its last cell. In the model each cell has its own.

use std::collections::HashMap;
use std::rc::Rc;

use docmeleon_core::{Budget, Color, Error, How, Length, What};
use docmeleon_text::{Alignment, Border, Cell, CellJoin, Row, RowHeight, Sides, VerticalAlign};

use super::properties::{
    Chars, Fonts, Lost, Paras, border, color, is_said, old_border, old_shade, read_chars, read_paras, shade,
    width,
};
use super::styles::Look;
use crate::bytes::{part, short, word};
use crate::prl::{Prl, prls};
use crate::records::{Records, StyleOf};

/// How far a style that is based on others is followed.
const DEEPEST: usize = 50;
/// The room between a cell's side and its text without a word on it.
const ROOM: Length = Length::twips(0);
/// Cells above each other are one also if their sides are this far apart, in twips.
const NEAR: i64 = 15;
/// A row of the table of cells is this long.
const CELL: usize = 20;

/// The parts of a table that a style can have looks for, by their bits. Of two that a cell is in, the later one counts.
const REGIONS: [u16; 13] = [0, 0x10, 0x20, 0x40, 0x80, 4, 8, 1, 2, 0x100, 0x200, 0x400, 0x800];
const WHOLE: usize = 0;

/// A line as a file says it: also that there is none.
type Line = Option<Border>;

/// Lines at the top, right, bottom and left, and the level and upright ones between cells.
type Lines = [Option<Line>; 6];

/// What a style says of a part of a table.
#[derive(Clone, Debug, Default)]
struct Part {
    lines: Lines,
    fill: Option<Color>,
    chars: Chars,
    paras: Paras,
}

#[derive(Clone, Debug, Default)]
struct Style {
    parts: [Part; REGIONS.len()],
    /// How many rows and columns make a band.
    bands: [Option<usize>; 2],
}

/// The styles of tables, each with the one that it is based on.
#[derive(Debug, Default)]
pub(super) struct TableStyles {
    known: HashMap<u16, (Option<u16>, Style)>,
    /// The looks that text has got from them so far, by style and by the parts that a cell is in.
    looks: HashMap<(Option<u16>, u32), Rc<Look>>,
}

/// The place in [`Lines`] of the sides in the order of the file: top, left, bottom, right, and those between cells.
const ORDER: [usize; 6] = [0, 3, 2, 1, 4, 5];

/// Reads the lines of a whole row, four or eight bytes each.
fn lines_of(bytes: &[u8], is_old: bool, lost: &mut Lost) -> Lines {
    let mut lines = Lines::default();
    let size = if is_old { 4 } else { 8 };
    for (own, to) in bytes.chunks_exact(size).zip(ORDER) {
        lines[to] = line_of(own, is_old, lost);
    }
    lines
}

fn line_of(bytes: &[u8], is_old: bool, lost: &mut Lost) -> Option<Line> {
    let side = if is_old { old_border } else { border };
    side(bytes, lost, What::Table).map(|(line, _)| line)
}

/// Parts of a style for some of the cells: a mask of bits, and what is said of these.
fn of_region<'b>(prl: &Prl<'b>) -> Option<(usize, &'b [u8])> {
    let bits = word(prl.operand, 0)?;
    let at = REGIONS.iter().position(|own| *own == bits && bits != 0)?;
    Some((at, &prl.operand[2..]))
}

impl TableStyles {
    /// Takes a style of a table.
    pub(super) fn add(
        &mut self,
        number: u16,
        raw: &StyleOf,
        records: &Records,
        fonts: &Fonts,
        lost: &mut Lost,
    ) {
        let mut style = Style::default();
        let said = |which: usize| records.table.get(raw.said[which].clone()).unwrap_or_default();
        for prl in prls(said(0)) {
            match prl.code {
                0xd66a => {
                    if let Some((at, own)) = of_region(&prl) {
                        style.parts[at].take(prls(own), lost);
                    }
                }
                0x3488 => style.bands[0] = Some(usize::from(prl.byte())).filter(|&n| n > 0),
                0x3489 => style.bands[1] = Some(usize::from(prl.byte())).filter(|&n| n > 0),
                _ => style.parts[WHOLE].take(std::iter::once(prl), lost),
            }
        }
        let nothing = (Chars::default(), Paras::default());
        style.parts[WHOLE].paras = read_paras(prls(said(1)), &nothing.1, lost).0;
        style.parts[WHOLE].chars = read_chars(prls(said(2)), &nothing.0, fonts, lost).0;
        for prl in prls(said(1)).filter(|prl| prl.code == 0xc666) {
            if let Some((at, own)) = of_region(&prl) {
                style.parts[at].paras = read_paras(prls(own), &nothing.1, lost).0;
            }
        }
        for prl in prls(said(2)).filter(|prl| prl.code == 0xca85) {
            if let Some((at, own)) = of_region(&prl) {
                style.parts[at].chars = read_chars(prls(own), &nothing.0, fonts, lost).0;
            }
        }
        self.known.insert(number, (raw.base, style));
    }

    /// A style with all that it has from those it is based on.
    fn whole(&self, number: Option<u16>) -> Style {
        let mut chain = Vec::new();
        let mut next = number;
        while let Some((base, style)) =
            next.and_then(|number| self.known.get(&number)).filter(|_| chain.len() < DEEPEST)
        {
            chain.push(style);
            next = *base;
        }
        let mut whole = Style::default();
        for style in chain.into_iter().rev() {
            for (part, over) in whole.parts.iter_mut().zip(&style.parts) {
                put_over(&mut part.lines, &over.lines);
                part.fill = over.fill.or(part.fill);
                (part.chars, part.paras) = (over.chars.over(&part.chars), over.paras.over(&part.paras));
            }
            whole.bands = [0, 1].map(|k| style.bands[k].or(whole.bands[k]));
        }
        whole
    }

    /// What a style says of text in these parts of a table.
    fn look(
        &mut self,
        number: Option<u16>,
        mask: u32,
        style: &Style,
        budget: &mut Budget,
    ) -> Result<Rc<Look>, Error> {
        let number = number.filter(|number| self.known.contains_key(number));
        let key = (number, mask);
        if let Some(look) = self.looks.get(&key) {
            return Ok(look.clone());
        }
        budget.memory(size_of::<Look>())?;
        let mut look = Look::default();
        for part in (0..REGIONS.len()).filter(|k| mask & 1 << k != 0).map(|k| &style.parts[k]) {
            (look.chars, look.paras) = (part.chars.over(&look.chars), part.paras.over(&look.paras));
        }
        if look.chars != Chars::default() || look.paras != Paras::default() {
            look.number = self.looks.len() + 1;
        }
        let look = Rc::new(look);
        self.looks.insert(key, look.clone());
        Ok(look)
    }
}

impl Part {
    /// Takes what is said of the lines and the colour of cells.
    fn take<'b>(&mut self, prls: impl Iterator<Item = Prl<'b>>, lost: &mut Lost) {
        for prl in prls {
            match prl.code {
                0xd605 => put_over(&mut self.lines, &lines_of(prl.operand, true, lost)),
                0xd613 => put_over(&mut self.lines, &lines_of(prl.operand, false, lost)),
                0xd47f | 0xd67f..=0xd684 => {
                    let to = [0, 2, 3, 1, 4, 5][usize::from((prl.code & 0xff) - 0x7f)];
                    self.lines[to] = line_of(prl.operand, false, lost).or(self.lines[to]);
                }
                0xd687 | 0xd660 => self.fill = shade(prl.operand).or(self.fill),
                _ => {}
            }
        }
    }
}

fn put_over(lines: &mut Lines, over: &Lines) {
    lines.iter_mut().zip(over).for_each(|(line, over)| *line = over.or(*line));
}

/// What is said of a cell.
#[derive(Clone, Debug, Default)]
struct RawCell {
    goes_down: bool,
    /// It is one with those above or below it.
    is_joined: bool,
    /// It goes on the one before it, and has a text of its own all the same.
    goes_across: bool,
    lines: [Option<Line>; 4],
    fill: Option<Color>,
    align: VerticalAlign,
    /// The room between its lines and its text above, at the right, below and at the left.
    room: [Option<Length>; 4],
    is_turned: bool,
}

/// What is said of a row, at its end.
#[derive(Clone, Debug, Default)]
pub(super) struct RawRow {
    /// Where the cells begin and end, in twips from the edge of the text.
    edges: Vec<i64>,
    cells: Vec<RawCell>,
    lines: Lines,
    /// Half the room between the texts of two cells.
    gap: i64,
    room: [Option<Length>; 4],
    alignment: Alignment,
    height: RowHeight,
    keep_together: bool,
    /// The same as an older one says it, which Word 2002 and later write and do not heed.
    was_kept_together: bool,
    heading: bool,
    is_backward: bool,
    style: Option<u16>,
    look: u16,
    floats: bool,
    is_changed: bool,
}

impl RawRow {
    /// The cells that something is said of, by two bytes: the first, and the one after the last.
    fn some(&mut self, bytes: &[u8]) -> &mut [RawCell] {
        let of = |at: usize| usize::from(bytes.get(at).copied().unwrap_or(0));
        let end = of(1).min(self.cells.len());
        &mut self.cells[of(0).min(end)..end]
    }

    /// Reads what is said of a row. `count` is how many cells its text has, `is_old` whether it is of Word 97 or 2000.
    pub(super) fn read(stretches: &[&[u8]], count: usize, is_old: bool, lost: &mut Lost) -> RawRow {
        let mut row = RawRow { look: 0x600, ..RawRow::default() };
        for prl in stretches.iter().flat_map(|said| prls(said)) {
            row.take(&prl, lost);
        }
        // Joined cells had to be kept together there, so that it says nothing then.
        row.keep_together |= is_old && row.was_kept_together && !row.cells.iter().any(|cell| cell.is_joined);
        // One that says nothing of its cells has them all as wide.
        while row.cells.len() < count {
            let last = row.edges.last().copied().unwrap_or(-row.gap);
            if row.edges.is_empty() {
                row.edges.push(last);
            }
            row.edges.push(last + 1440);
            row.cells.push(RawCell::default());
        }
        row.cells.truncate(count);
        row.edges.truncate(count + 1);
        for at in 1..row.edges.len() {
            row.edges[at] = row.edges[at].max(row.edges[at - 1]);
        }
        row
    }

    fn take(&mut self, prl: &Prl, lost: &mut Lost) {
        let bytes = prl.operand;
        let on = prl.byte() != 0;
        match prl.code {
            0x5400 | 0x548a => {
                self.alignment = match prl.word() {
                    1 => Alignment::Center,
                    2 => Alignment::Right,
                    _ => Alignment::Left,
                };
            }
            0x9601 => {
                // The place of the text in the first cell.
                let by = self.edges.first().map(|first| i64::from(prl.short()) - self.gap - first);
                self.edges.iter_mut().for_each(|edge| *edge += by.unwrap_or(0));
            }
            0x9602 => {
                let new = i64::from(prl.short()).max(0);
                if let Some(first) = self.edges.first_mut() {
                    *first += self.gap - new;
                }
                self.gap = new;
            }
            0x3403 => self.was_kept_together = on,
            0x3466 => self.keep_together = on,
            0x3404 => self.heading = on,
            0xd605 => put_over(&mut self.lines, &lines_of(bytes, true, lost)),
            0xd613 => put_over(&mut self.lines, &lines_of(bytes, false, lost)),
            0x9407 => {
                self.height = match prl.short() {
                    0 => RowHeight::Auto,
                    n @ 1.. => RowHeight::AtLeast(Length::twips(n.into())),
                    n => RowHeight::Exactly(Length::twips(-i64::from(n))),
                };
            }
            0xd608 => self.define(bytes, lost),
            0xd609 => {
                for (cell, own) in self.cells.iter_mut().zip(bytes.as_chunks::<2>().0) {
                    cell.fill = word(own, 0).map(old_shade);
                }
            }
            0xd612 | 0xd616 | 0xd60c => {
                let from = match prl.code {
                    0xd612 => 0,
                    0xd616 => 22,
                    _ => 44,
                };
                for (cell, own) in self.cells.iter_mut().skip(from).zip(bytes.as_chunks::<10>().0) {
                    cell.fill = shade(own);
                }
            }
            0xd61a..=0xd61d => {
                let side = [0, 3, 2, 1][usize::from(prl.code - 0xd61a)];
                for (cell, own) in self.cells.iter_mut().zip(bytes.as_chunks::<4>().0) {
                    if let Some(Some(line)) = &mut cell.lines[side]
                        && *own != [0xff; 4]
                    {
                        line.color = color(own);
                    }
                }
            }
            0xd620 | 0xd62f => {
                let is_old = prl.code == 0xd620;
                let line = line_of(part(bytes, 3, 8), is_old, lost);
                let sides = bytes.get(2).copied().unwrap_or(0);
                for cell in self.some(bytes) {
                    for (bit, side) in [0, 3, 2, 1].into_iter().enumerate() {
                        if sides & 1 << bit != 0 {
                            cell.lines[side] = line.or(cell.lines[side]);
                        }
                    }
                }
            }
            0xd62d | 0xd62e | 0xd670 if bytes.len() >= 12 => {
                let fill = shade(&bytes[2..]);
                let is_odd = prl.code == 0xd62e;
                for (at, cell) in self.some(bytes).iter_mut().enumerate() {
                    if !is_odd || at % 2 == 0 {
                        cell.fill = fill;
                    }
                }
            }
            0x7621 => {
                let (at, count) = (usize::from(prl.byte()), usize::from(bytes[1]).min(63));
                let wide = i64::from(short(bytes, 2).unwrap_or(0)).max(0);
                let at = at.min(self.cells.len());
                if self.edges.is_empty() {
                    self.edges.push(-self.gap);
                }
                let from = self.edges[at];
                for edge in &mut self.edges[at + 1..] {
                    *edge += wide * count as i64;
                }
                let new = (1..=count as i64).map(|k| from + k * wide);
                self.edges.splice(at + 1..at + 1, new);
                self.cells.splice(at..at, std::iter::repeat_n(RawCell::default(), count));
            }
            0x5622 => {
                let end = usize::from(bytes[1]).min(self.cells.len());
                let at = usize::from(prl.byte()).min(end);
                if end > at {
                    let by = self.edges[end] - self.edges[at];
                    self.edges.drain(at + 1..=end);
                    self.edges[at + 1..].iter_mut().for_each(|edge| *edge -= by);
                    self.cells.drain(at..end);
                }
            }
            0x7623 => {
                let end = usize::from(bytes[1]).min(self.cells.len());
                let wide = i64::from(short(bytes, 2).unwrap_or(0)).max(0);
                for at in usize::from(prl.byte())..end {
                    let by = wide - (self.edges[at + 1] - self.edges[at]);
                    self.edges[at + 1..].iter_mut().for_each(|edge| *edge += by);
                }
            }
            0x5624 => {
                for (at, cell) in self.some(bytes).iter_mut().enumerate() {
                    cell.goes_across = at > 0;
                }
            }
            0xd62b => {
                let at = usize::from(prl.byte());
                if let Some(cell) = self.cells.get_mut(at) {
                    cell.goes_down = bytes.get(1) == Some(&1);
                    cell.is_joined = bytes.get(1).is_some_and(|&how| how != 0);
                }
            }
            0xd62c => {
                let align = align(bytes.get(2).copied().unwrap_or(0));
                self.some(bytes).iter_mut().for_each(|cell| cell.align = align);
            }
            0x7629 => {
                let is_turned = word(bytes, 2).is_some_and(|flow| flow != 0);
                self.some(bytes).iter_mut().for_each(|cell| cell.is_turned = is_turned);
            }
            0xd632 | 0xd634 | 0xd63e => {
                let room = width(bytes, 3);
                let sides = bytes.get(2).copied().unwrap_or(0);
                let is_said = |(bit, _): &(usize, usize)| sides & 1 << bit != 0;
                for (_, side) in [0, 3, 2, 1].into_iter().enumerate().filter(is_said) {
                    if prl.code == 0xd632 {
                        self.some(bytes).iter_mut().for_each(|cell| cell.room[side] = room);
                    } else {
                        self.room[side] = room;
                    }
                }
            }
            0xd633 if is_said(part(bytes, 3, 4), 0) || word(bytes, 4).is_some_and(|n| n != 0) => {
                lost.push((What::Table, How::Approximated));
            }
            0x560b | 0x5664 => self.is_backward = prl.word() != 0,
            0x563a => self.style = Some(prl.word()),
            0x740a => self.look = word(bytes, 2).unwrap_or(0),
            0x360d | 0x940e | 0x940f => self.floats |= bytes.iter().any(|&byte| byte != 0),
            0xd667 => self.is_changed |= on,
            _ => {}
        }
    }

    /// The table of the cells: where they begin and end, and twenty bytes for each.
    fn define(&mut self, bytes: &[u8], lost: &mut Lost) {
        let count = usize::from(bytes.first().copied().unwrap_or(0)).min(64);
        let edge = |at: usize| short(bytes, 1 + 2 * at).map(i64::from);
        self.edges = (0..=count).map_while(edge).collect();
        let count = self.edges.len().saturating_sub(1);
        let from = 1 + 2 * (count + 1);
        self.cells = (0..count).map(|at| cell_of(part(bytes, from + at * CELL, CELL), lost)).collect();
    }

    /// The room beside the text in the cells, and whether it is the same in all of them and at both sides, as it is in the model.
    fn padding(&self) -> (Length, bool) {
        let gap = Length::twips(self.gap);
        let usual = [ROOM, gap, ROOM, gap];
        let row = [0, 1, 2, 3].map(|side| self.room[side].unwrap_or(usual[side]));
        let of = |cell: &RawCell| [0, 1, 2, 3].map(|side| cell.room[side].unwrap_or(row[side]));
        let own = self.cells.first().map_or(row, of);
        let is_same = own == [Length::ZERO, own[1], Length::ZERO, own[1]];
        let half = Length::twips((own[1] + own[3]).scaled(1, 2).in_units(docmeleon_core::Unit::TWIP));
        (half, is_same && self.cells.iter().all(|cell| of(cell) == own))
    }
}

fn align(number: u8) -> VerticalAlign {
    match number {
        1 => VerticalAlign::Middle,
        2 => VerticalAlign::Bottom,
        _ => VerticalAlign::Top,
    }
}

fn cell_of(bytes: &[u8], lost: &mut Lost) -> RawCell {
    let flags = word(bytes, 0).unwrap_or(0);
    let mut cell = RawCell {
        goes_across: flags & 3 == 1,
        goes_down: flags >> 5 & 3 == 1,
        is_joined: flags >> 5 & 3 != 0,
        align: align((flags >> 7 & 3) as u8),
        is_turned: flags >> 2 & 7 != 0,
        ..RawCell::default()
    };
    for (at, side) in [0, 3, 2, 1].into_iter().enumerate() {
        let own = part(bytes, 4 + 4 * at, 4);
        // Four zeros say nothing: the lines of the row count.
        cell.lines[side] = line_of(own, true, lost).filter(|_| own != [0; 4]);
    }
    cell
}

/// A row whose text is yet to come.
#[derive(Debug, Default)]
pub(super) struct Planned {
    pub(super) row: Row,
    /// What the table says of the text in each cell.
    pub(super) looks: Vec<Rc<Look>>,
    /// Those that go on the one before them.
    pub(super) goes_across: Vec<bool>,
    /// Its cells go from right to left.
    pub(super) is_backward: bool,
}

/// Puts together what is said of the rows of a table.
pub(super) fn plan(
    mut rows: Vec<RawRow>,
    styles: &mut TableStyles,
    lost: &mut Lost,
    budget: &mut Budget,
) -> Result<Vec<Planned>, Error> {
    let cells: usize = rows.iter().map(|row| row.cells.len()).sum();
    budget.memory(cells * size_of::<Cell>() + rows.len() * 2 * size_of::<Planned>())?;
    let last = rows.len().saturating_sub(1);
    let mut planned: Vec<Planned> = Vec::with_capacity(rows.len());
    let mut has_other_room = false;
    if rows.iter().any(|row| row.floats) {
        lost.push((What::Table, How::Approximated));
    }
    let mut known: Option<(Option<u16>, Style)> = None;
    for r in 0..rows.len() {
        budget.work(rows[r].cells.len().saturating_mul(REGIONS.len()))?;
        let (before, rest) = rows.split_at_mut(r);
        let (above, row) = (before.last(), &mut rest[0]);
        if known.as_ref().is_none_or(|(number, _)| *number != row.style) {
            known = Some((row.style, styles.whole(row.style)));
        }
        let Some((_, style)) = &known else { continue };
        let joins = join(row, above);
        for (c, over) in joins.iter().enumerate() {
            if let (Some(at), Some(planned)) = (over, planned.last_mut())
                && let Some(over) = planned.row.cells.get_mut(*at)
            {
                if over.join == CellJoin::None {
                    over.join = CellJoin::First;
                }
            } else if row.cells[c].goes_down && above.is_some() {
                lost.push((What::Table, How::Approximated));
            }
        }
        if row.cells.iter().any(|cell| cell.is_turned) {
            lost.push((What::Table, How::Approximated));
        }
        if row.is_changed {
            lost.push((What::Revision, How::Dropped));
        }
        let (padding, is_same) = row.padding();
        has_other_room |= !is_same;
        let mut new = Planned {
            row: Row {
                alignment: row.alignment,
                left: Length::twips(row.edges.first().copied().unwrap_or(0)),
                height: row.height,
                padding,
                heading: row.heading,
                keep_together: row.keep_together,
                cells: Vec::with_capacity(row.cells.len()),
            },
            is_backward: row.is_backward,
            ..Planned::default()
        };
        let count = row.cells.len();
        for (c, cell) in row.cells.iter().enumerate() {
            let place = Place {
                row: (r, last),
                column: c,
                ends: (c == 0, c + 1 == count),
                look: which(row.look),
                bands: style.bands.map(|n| n.unwrap_or(1)),
            };
            let mut sides = [None; 4];
            let mut fill = None;
            let mut mask = 0;
            for (k, part) in style.parts.iter().enumerate() {
                let Some(of) = place.sides(k) else { continue };
                mask |= 1 << k;
                sides = pick(&part.lines, of, sides);
                fill = part.fill.or(fill);
            }
            sides = pick(&row.lines, place.sides(WHOLE).unwrap_or([true; 4]), sides);
            let [top, right, bottom, left] =
                [0, 1, 2, 3].map(|side| cell.lines[side].or(sides[side]).flatten());
            new.row.cells.push(Cell {
                width: Length::twips(row.edges[c + 1] - row.edges[c]),
                join: if joins[c].is_some() { CellJoin::WithAbove } else { CellJoin::None },
                borders: Sides { top, right, bottom, left },
                fill: cell.fill.filter(|fill| *fill != Color::Auto).or(fill).unwrap_or_default(),
                align: cell.align,
                blocks: Vec::new(),
            });
            new.goes_across.push(cell.goes_across && c > 0);
            new.looks.push(styles.look(row.style, mask, style, budget)?);
        }
        planned.push(new);
    }
    if has_other_room {
        lost.push((What::Table, How::Approximated));
    }
    Ok(planned)
}

/// Finds which cells go on the ones above them: for each the place of that in the row above. Sides that are nearly the same become
/// the same.
fn join(row: &mut RawRow, above: Option<&RawRow>) -> Vec<Option<usize>> {
    let mut joins = vec![None; row.cells.len()];
    let Some(above) = above else { return joins };
    for (c, join) in joins.iter_mut().enumerate().filter(|(c, _)| row.cells[*c].goes_down) {
        let own = [row.edges[c], row.edges[c + 1]];
        let at = above.edges.partition_point(|&edge| edge < own[0] - NEAR);
        // Of several that are near, one that ends at the right place.
        let near = |at: &usize| {
            let Some(sides) = above.edges.get(*at..*at + 2) else { return false };
            (sides[0] - own[0]).abs() <= NEAR && (sides[1] - own[1]).abs() <= NEAR
        };
        *join = (at..above.cells.len()).take(4).find(near).filter(|_| own[0] < own[1]);
    }
    for c in 0..joins.len() {
        if let Some(at) = joins[c] {
            let is_right = |edges: &[i64], c: usize, new: i64| {
                (c == 0 || edges[c - 1] <= new) && edges.get(c + 1).is_none_or(|&next| new <= next)
            };
            for k in [0, 1] {
                let new = above.edges[at + k];
                if is_right(&row.edges, c + k, new) {
                    row.edges[c + k] = new;
                }
            }
            // One that could not be made the same is not one with the cell above it.
            if [row.edges[c], row.edges[c + 1]] != [above.edges[at], above.edges[at + 1]] {
                joins[c] = None;
            }
        }
    }
    joins
}

/// Which parts of the style a table wants: the first row, the last row, the first and the last column, bands of rows and of columns.
fn which(bits: u16) -> [bool; 6] {
    [
        bits & 0x20 != 0,
        bits & 0x40 != 0,
        bits & 0x80 != 0,
        bits & 0x100 != 0,
        bits & 0x200 == 0,
        bits & 0x400 == 0,
    ]
}

/// Where a cell is in its table.
struct Place {
    /// Its row, and the last one.
    row: (usize, usize),
    column: usize,
    /// Whether it is the first and the last of its row.
    ends: (bool, bool),
    look: [bool; 6],
    bands: [usize; 2],
}

impl Place {
    /// Whether the cell is in one of the [`REGIONS`], and then whether its top, right, bottom and left are sides of that.
    fn sides(&self, region: usize) -> Option<[bool; 4]> {
        let ((row, last), (first, end)) = (self.row, self.ends);
        let [first_row, last_row, first_column, last_column, rows, columns] = self.look;
        let in_first_row = first_row && row == 0;
        let in_last_row = last_row && row == last && row > 0;
        let (in_first, in_last) = (first_column && first, last_column && end && !first);
        // The bands begin after the first row and column where these have looks of their own.
        let band = |at: usize, after: bool, size: usize| {
            let at = at.checked_sub(usize::from(after))?;
            Some((at / size % 2, at % size == 0, (at + 1) % size == 0))
        };
        let of_row = band(row, first_row, self.bands[0]).filter(|_| rows && !in_last_row);
        let of_column = band(self.column, first_column, self.bands[1]).filter(|_| columns && !in_last);
        let all = [true; 4];
        match region {
            WHOLE => Some([row == 0, end, row == last, first]),
            1 | 2 => {
                let (which, left, right) = of_column?;
                (which == region - 1).then_some([row == 0, right || end, row == last, left])
            }
            3 | 4 => {
                let (which, top, bottom) = of_row?;
                (which == region - 3).then_some([top, end, bottom || row == last, first])
            }
            5 => in_first.then_some([row == 0, true, row == last, true]),
            6 => in_last.then_some([row == 0, true, row == last, true]),
            7 => in_first_row.then_some([true, end, true, first]),
            8 => in_last_row.then_some([true, end, true, first]),
            9 => (in_first_row && in_last).then_some(all),
            10 => (in_first_row && in_first).then_some(all),
            11 => (in_last_row && in_last).then_some(all),
            _ => (in_last_row && in_first).then_some(all),
        }
    }
}

/// The lines of a cell by those of a part of the table it is in, over the ones it has.
fn pick(lines: &Lines, sides: [bool; 4], under: [Option<Line>; 4]) -> [Option<Line>; 4] {
    [0, 1, 2, 3].map(|side| lines[if sides[side] { side } else { 4 + side % 2 }].or(under[side]))
}
