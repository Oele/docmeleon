//! Tables out of lines with rules.
//!
//! Ichitaro has no tables of cells: the user draws rules between the letters, each at a column. Lines that have any, one after the
//! other, are read as one table. A line with rules across parts its rows, and rules up and down part the cells of a row.

use std::collections::BTreeMap;

use docmeleon_core::{Budget, Error, Length};
use docmeleon_text::{Block, Border, Cell, CellJoin, Row, RowHeight, Sides, Table};

use crate::model::{Column, HALF, Line, Piece, Thing};

/// A rule across, from a column to another.
type Across = (Column, Column, Border);

/// The lines of text between two rules across.
#[derive(Default)]
struct Strip<'l> {
    lines: Vec<&'l Line>,
    /// The rules up and down, by their columns.
    uprights: BTreeMap<Column, Border>,
}

/// Where a cell is that others are joined with: its row, its place there, and its columns.
type Root = (usize, usize);

pub(crate) fn has_rules(line: &Line) -> bool {
    line.pieces.iter().any(|piece| piece.thing.is_rule())
}

/// Whether there is a rule up or down in a line.
pub(crate) fn has_uprights(line: &Line) -> bool {
    line.pieces.iter().any(|piece| matches!(piece.thing, Thing::Upright(..)))
}

fn is_blank(piece: &Piece) -> bool {
    match &piece.thing {
        Thing::Text(text) => text.chars().all(char::is_whitespace),
        Thing::Tab => true,
        _ => piece.thing.is_rule(),
    }
}

/// Letters of another size take more or fewer columns than their number says. The lines of a table are as wide as each other; so
/// what one lacks is spread over such letters.
pub(crate) fn level(
    lines: &mut [Line],
    is_sized: impl Fn(usize) -> bool,
    budget: &mut Budget,
) -> Result<(), Error> {
    let end = |line: &Line| line.pieces.last().map_or(0, |piece| piece.at.saturating_add(piece.width));
    for table in lines.chunk_by_mut(|line, next| has_rules(line) && has_rules(next)) {
        budget.work(table.len())?;
        let mut ends: BTreeMap<Column, usize> = BTreeMap::new();
        for line in table.iter() {
            *ends.entry(end(line)).or_default() += 1;
        }
        // The width that most of them have.
        let Some((&width, _)) = ends.iter().max_by_key(|(_, count)| **count) else { continue };
        for line in table {
            let own = end(line);
            let sized = |piece: &Piece| matches!(piece.thing, Thing::Text(_)) && is_sized(piece.look);
            let room: u64 =
                line.pieces.iter().filter(|piece| sized(piece)).map(|piece| u64::from(piece.width)).sum();
            let lacks = i64::from(width) - i64::from(own);
            if lacks == 0 || room == 0 || lacks.unsigned_abs() > 4 * room {
                continue;
            }
            let (mut before, mut moved) = (0, 0);
            for piece in &mut line.pieces {
                piece.at = Column::try_from(i64::from(piece.at) + moved).unwrap_or_default();
                if sized(piece) {
                    before += i64::from(piece.width);
                    let all = lacks * before / room as i64;
                    piece.width = Column::try_from(i64::from(piece.width) + all - moved).unwrap_or_default();
                    moved = all;
                }
            }
        }
    }
    Ok(())
}

/// The rules across a line: through its middle, and below it.
pub(crate) fn across(line: &Line, below: bool) -> Vec<Across> {
    let own = line.pieces.iter().filter_map(|piece| match piece.thing {
        Thing::Across(border) if !below => Some((piece.at, piece.at + piece.width, border)),
        Thing::Below(border) if below => Some((piece.at, piece.at + piece.width, border)),
        _ => None,
    });
    own.collect()
}

/// The rule over most of the way from a column to another, and whether there is any at all.
fn over(
    rules: &[Across],
    from: Column,
    to: Column,
    budget: &mut Budget,
) -> Result<(Option<Border>, bool), Error> {
    budget.work(rules.len())?;
    let mut covered = 0;
    let mut longest = (0, None);
    for &(start, end, border) in rules {
        let own = end.min(to).saturating_sub(start.max(from));
        covered += own;
        if own > longest.0 {
            longest = (own, Some(border));
        }
    }
    Ok((longest.1.filter(|_| covered >= (to - from).div_ceil(2)), covered > 0))
}

/// Ends a row with rules across.
fn close<'l>(
    strip: Strip<'l>,
    mut cut: Vec<Across>,
    strips: &mut Vec<Strip<'l>>,
    cuts: &mut Vec<Vec<Across>>,
) {
    match cuts.last_mut() {
        // Nothing between two rules: they are one.
        Some(last) if strip.lines.is_empty() && strip.uprights.is_empty() => last.append(&mut cut),
        _ => {
            strips.push(strip);
            cuts.push(cut);
        }
    }
}

/// The rows of a table, and the rules above each of them; the last are those below the table.
fn strips(lines: &[Line]) -> (Vec<Strip<'_>>, Vec<Vec<Across>>) {
    let mut strips = Vec::new();
    let mut cuts = vec![Vec::new()];
    let mut strip = Strip::default();
    for line in lines {
        let uprights = line.pieces.iter().filter_map(|piece| match piece.thing {
            Thing::Upright(up, down) => Some((piece.at, up, down)),
            _ => None,
        });
        let middle = across(line, false);
        if middle.is_empty() {
            if strip.lines.is_empty() {
                strip.uprights.clear();
            }
            for (at, up, down) in uprights {
                if let Some(border) = up.or(down) {
                    strip.uprights.entry(at).or_insert(border);
                }
            }
            strip.lines.push(line);
            let below = across(line, true);
            if !below.is_empty() {
                close(std::mem::take(&mut strip), below, &mut strips, &mut cuts);
            }
            continue;
        }
        // Text between rules across belongs to what is above it, or below it if nothing is.
        let has_text = line.pieces.iter().any(|piece| !is_blank(piece));
        let is_first = strip.lines.is_empty();
        if has_text && !is_first {
            strip.lines.push(line);
        }
        close(std::mem::take(&mut strip), middle, &mut strips, &mut cuts);
        if has_text && is_first {
            strip.lines.push(line);
        }
        strip.uprights = uprights.filter_map(|(at, _, down)| Some((at, down?))).collect();
    }
    if !strip.lines.is_empty() {
        close(strip, Vec::new(), &mut strips, &mut cuts);
    }
    (strips, cuts)
}

/// A cell before its text is made.
struct Own<'l> {
    cell: Cell,
    lines: Vec<Vec<&'l Piece>>,
}

/// Makes a table of lines with rules. `fill` makes the text of a cell.
pub(crate) fn table(
    lines: &[Line],
    column: Length,
    pitch: Length,
    budget: &mut Budget,
    mut fill: impl FnMut(&mut Budget, &[Vec<&Piece>]) -> Result<Vec<Block>, Error>,
) -> Result<Table, Error> {
    let of = |columns: Column| column.scaled(i64::from(columns), 1);
    let (strips, cuts) = strips(lines);
    let ends = |piece: &Piece| piece.at.saturating_add(piece.width);
    let pieces = || lines.iter().flat_map(|line| &line.pieces);
    let first = pieces().filter(|piece| piece.thing.is_rule()).map(|piece| piece.at).min().unwrap_or(0);
    let last = pieces().filter(|piece| piece.thing.is_rule()).map(ends).max().unwrap_or(0);
    // What stands before the first rule is a cell too, if it is more than blanks. A rule is in the middle of its sign, so that text
    // above it begins a little before it.
    let is_before = |piece: &Piece| piece.at.saturating_add(HALF) < first && !is_blank(piece);
    let start = if pieces().any(is_before) { 0 } else { first };

    let mut rows: Vec<(Vec<Own<'_>>, Length)> = Vec::new();
    // The cells of the row before by their columns, each with where it starts.
    let mut above: BTreeMap<(Column, Column), Root> = BTreeMap::new();
    for (row, strip) in strips.iter().enumerate() {
        let mut edges: Vec<(Column, Option<Border>)> =
            strip.uprights.iter().map(|(&at, &border)| (at, Some(border))).collect();
        budget.memory(size_of::<(Column, Option<Border>)>() * (edges.len() + 2))?;
        if edges.first().is_none_or(|&(at, _)| at > start) {
            edges.insert(0, (start, None));
        }
        let texts = strip.lines.iter().flat_map(|line| &line.pieces).filter(|piece| !is_blank(piece));
        let text_end = texts.map(ends).max().unwrap_or(0);
        let right = edges.last().map_or(0, |&(at, _)| at);
        if text_end > right {
            edges.push((text_end, None));
        } else if edges.len() == 1 {
            edges.push((last.max(start + HALF), None));
        }
        let mut cells: Vec<Own<'_>> = Vec::new();
        for pair in edges.windows(2) {
            budget.memory(size_of::<Own<'_>>())?;
            let [(from, left), (to, right)] = [pair[0], pair[1]];
            let (top, _) = over(&cuts[row], from, to, budget)?;
            let (bottom, _) = over(&cuts[row + 1], from, to, budget)?;
            let borders = Sides { top, right, bottom, left };
            let cell = Cell { width: of(to - from), borders, ..Cell::default() };
            cells.push(Own { cell, lines: Vec::new() });
        }
        for line in &strip.lines {
            for own in &mut cells {
                budget.memory(size_of::<Vec<&Piece>>())?;
                own.lines.push(Vec::new());
            }
            for piece in line.pieces.iter().filter(|piece| !piece.thing.is_rule()) {
                let cell = edges.partition_point(|&(at, _)| at <= piece.at).saturating_sub(1);
                let cell = cell.min(cells.len() - 1);
                budget.memory(size_of::<&Piece>())?;
                if let Some(own) = cells[cell].lines.last_mut() {
                    own.push(piece);
                }
            }
        }
        // One without a rule above it goes on with that above it, if that is as wide.
        let mut own_places = BTreeMap::new();
        for (number, pair) in edges.windows(2).enumerate() {
            let columns = (pair[0].0, pair[1].0);
            let (_, is_cut) = over(&cuts[row], columns.0, columns.1, budget)?;
            let root = above.get(&columns).copied().filter(|_| !is_cut);
            if let Some((root_row, root_cell)) = root {
                let own = &mut cells[number];
                own.cell.join = CellJoin::WithAbove;
                let mut lines = std::mem::take(&mut own.lines);
                let root = &mut rows[root_row].0[root_cell];
                root.cell.join = CellJoin::First;
                root.lines.append(&mut lines);
            }
            own_places.insert(columns, root.unwrap_or((row, number)));
        }
        above = own_places;
        let height = strip.lines.iter().map(|line| line.pitch.unwrap_or(pitch));
        rows.push((cells, height.fold(Length::ZERO, |all, own| all + own)));
    }
    let mut table = Table::default();
    for (cells, height) in rows {
        // Letters that are a little wider than their room still fit.
        let mut row = Row {
            left: of(start),
            height: RowHeight::AtLeast(height),
            padding: Sides::beside(column.scaled(1, 4)),
            ..Row::default()
        };
        for own in cells {
            let blocks = fill(budget, &own.lines)?;
            row.cells.push(Cell { blocks, ..own.cell });
        }
        table.rows.push(row);
    }
    Ok(table)
}
