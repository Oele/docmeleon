//! Tables.
//!
//! A table is a layout with one or two others in it: one for the cells, and before it one that names the rows that are its heading. The
//! layout with the cells has a row of rows, and each of those one of cells. What is in the table itself, its size, stands apart.

use std::collections::{BTreeMap, HashSet};

use docmeleon_core::{Error, How, Length, What};
use docmeleon_text::{Alignment, Block, Border, Cell, CellJoin, Paragraph, Row, RowHeight, Sides, Table};

use crate::layouts::{Layout, Layouts, line};
use crate::objects::{Id, tag};
use crate::props::{fill, length};
use crate::read::{Flow, Reader};

/// No table is wider or longer. The program has at most 255 columns and 8,192 rows.
const MOST_COLUMNS: u16 = 1024;
/// How many cells of a row can be a part of others.
const MOST_COVERED: u16 = MOST_COLUMNS;

/// A cell that goes on in the rows below it.
#[derive(Clone)]
struct Above {
    /// How many more rows it is in.
    rows: u16,
    columns: u16,
    borders: Sides<Option<Border>>,
    color: docmeleon_core::Color,
}

impl<'a> Reader<'a> {
    /// The table in a layout.
    pub(crate) fn table(&mut self, of: &Layout<'a>, flow: &mut Flow) -> Result<Option<Table>, Error> {
        let within = self.within(of)?;
        let Some(cells) = within.iter().find(|own| own.tag == tag::TABLE_LAYOUT) else {
            self.damage();
            return Ok(None);
        };
        let mut headings = HashSet::new();
        for own in within.iter().filter(|own| own.tag == tag::HEADING_LAYOUT) {
            let mut next = own.node.inner;
            while let Some(row) = line(self.objects, next).filter(|_| headings.len() < 0x2000) {
                self.budget.work(1)?;
                match row.repeats {
                    Some(id) if headings.insert(id) => next = row.node.0,
                    _ => break,
                }
            }
        }
        let widths = self.widths(cells, flow.width)?;
        let (left, alignment) = place(self.layouts, of);
        let mut table = Table::default();
        let mut above: BTreeMap<u16, Above> = BTreeMap::new();
        let mut padding = None;
        let mut next = cells.node.inner;
        let mut seen = HashSet::new();
        while let Some((id, row)) = next.and_then(|id| Some((id, line(self.objects, Some(id))?))) {
            self.budget.memory(size_of::<Row>() + size_of::<Id>())?;
            if !seen.insert(id) {
                self.damage();
                break;
            }
            next = row.node.0;
            let mut own = BTreeMap::new();
            let mut cell = row.node.1;
            let mut covered = 0;
            while let Some((kind, mut numbers)) = self.objects.any(cell) {
                self.budget.memory(size_of::<Layout<'_>>())?;
                if kind == tag::COVERED_CELL {
                    // One that is a part of another cell says nothing of its own.
                    covered += 1;
                    cell = numbers.node().and_then(|node| node.next).filter(|_| covered < MOST_COVERED);
                    continue;
                }
                let Some(found) = self.layouts.get(cell) else { break };
                cell = found.node.next;
                if !matches!(kind, tag::CELL | tag::JOINED_CELL) || found.place[1] >= MOST_COLUMNS {
                    break;
                }
                if own.insert(found.place[1], found).is_some() {
                    self.damage();
                    break;
                }
            }
            let mut cells = Vec::new();
            let mut at = 0;
            while usize::from(at) < widths.len() || own.last_key_value().is_some_and(|(last, _)| *last >= at)
            {
                self.budget.memory(size_of::<Cell>() + size_of::<Paragraph>() + size_of::<Block>())?;
                let width = |columns: u16| {
                    (at..at + columns).fold(Length::ZERO, |sum, at| {
                        sum + widths.get(usize::from(at)).copied().unwrap_or(USUAL_WIDTH)
                    })
                };
                if let Some(joined) = above.get_mut(&at) {
                    let columns = joined.columns;
                    cells.push(Cell {
                        width: width(columns),
                        join: CellJoin::WithAbove,
                        borders: joined.borders,
                        fill: joined.color,
                        blocks: vec![Block::Paragraph(Paragraph::default())],
                        ..Cell::default()
                    });
                    joined.rows -= 1;
                    if joined.rows == 0 {
                        above.remove(&at);
                    }
                    at += columns;
                    let after = own.split_off(&at);
                    if !own.is_empty() {
                        // Another cell stands in its place.
                        self.damage();
                    }
                    own = after;
                    continue;
                }
                let Some(found) = own.remove(&at) else {
                    cells.push(Cell {
                        width: width(1),
                        blocks: vec![Block::Paragraph(Paragraph::default())],
                        ..Cell::default()
                    });
                    at += 1;
                    continue;
                };
                // It ends where another one begins, and where the table does.
                let end = [own.keys().next(), above.range(at..).next().map(|(at, _)| at)];
                let end = end.into_iter().flatten().copied().min().unwrap_or(u16::MAX);
                let end = end.min((widths.len() as u16).max(at + 1));
                let columns = found.span[1].clamp(1, end - at);
                let margins = self.layouts.inherited(found, Layout::margins).unwrap_or_default();
                padding.get_or_insert(margins);
                let cell = self.cell(found, width(columns), margins, flow)?;
                if found.span[0] > 1 {
                    let (borders, color) = (cell.borders, cell.fill);
                    above.insert(at, Above { rows: found.span[0] - 1, columns, borders, color });
                }
                cells.push(cell);
                at += columns;
            }
            table.rows.push(Row {
                cells,
                alignment,
                left,
                height: row.size.map_or(RowHeight::Auto, RowHeight::AtLeast),
                heading: headings.contains(&id),
                ..Row::default()
            });
        }
        let [left, top, right, bottom] = padding.unwrap_or_default().map(|side| side.max(Length::ZERO));
        for row in &mut table.rows {
            row.padding = Sides { left, top, right, bottom };
        }
        // Only the first rows of a table can be its heading.
        let first = table.rows.iter().take_while(|row| row.heading).count();
        if table.rows[first..].iter().any(|row| row.heading) {
            self.lose(What::Table, How::Approximated);
            table.rows[first..].iter_mut().for_each(|row| row.heading = false);
        }
        Ok(Some(table).filter(|table| !table.rows.is_empty()))
    }

    /// How wide its columns are. Of some it says so, and the others share what is left of the width of its frame. If nothing is, they
    /// are as wide as it says of all.
    fn widths(&mut self, of: &Layout<'a>, all: Length) -> Result<Vec<Length>, Error> {
        let size = self.objects.get(of.content, tag::TABLE).and_then(|mut numbers| {
            numbers.content()?;
            numbers.u16()?;
            let columns = numbers.u16()?;
            numbers.i32()?;
            Some((columns, numbers.i32()?))
        });
        let (columns, usual) = size.unwrap_or((0, 0));
        let usual = if usual > 0 { length(usual) } else { USUAL_WIDTH };
        let mut widths = vec![None; columns.min(MOST_COLUMNS).into()];
        self.budget.memory(widths.len() * size_of::<Option<Length>>())?;
        let mut next = of.first_column;
        for _ in 0..widths.len() {
            let Some(column) = line(self.objects, next) else { break };
            next = column.node.0;
            if let (Some(width), Some(size)) = (widths.get_mut(usize::from(column.number)), column.size) {
                *width = Some(size);
            }
        }
        let said = widths.iter().flatten().fold(Length::ZERO, |sum, own| sum + *own);
        let others = widths.iter().filter(|own| own.is_none()).count() as i64;
        let share = (all - said).scaled(1, others.max(1));
        let share = if share < LEAST_WIDTH { usual } else { share };
        Ok(widths.into_iter().map(|own| own.unwrap_or(share)).collect())
    }

    fn cell(
        &mut self,
        of: &Layout<'a>,
        width: Length,
        margins: [Length; 4],
        flow: &mut Flow,
    ) -> Result<Cell, Error> {
        let borders = self.layouts.inherited(of, Layout::borders).unwrap_or_default();
        let behind = self.layouts.inherited(of, Layout::fill).and_then(|mut own| fill(&mut own));
        let (color, is_near) = behind.unwrap_or_default();
        if is_near {
            self.lose(What::Table, How::Approximated);
        }
        let mut inner = flow.inner(width - margins[0] - margins[2]);
        let mut blocks = match of.content {
            Some(_) => self.content(of, &mut inner)?,
            None => Vec::new(),
        };
        flow.numbers = inner.numbers;
        if !matches!(blocks.last(), Some(Block::Paragraph(_))) {
            // A cell ends with a paragraph.
            blocks.push(Block::Paragraph(Paragraph::default()));
        }
        let join = if of.span[0] > 1 { CellJoin::First } else { CellJoin::None };
        Ok(Cell { width, join, borders, fill: color, blocks, ..Cell::default() })
    }
}

/// How wide a column is of which nothing is known, and how wide each one is at least.
const USUAL_WIDTH: Length = Length::points(72);
const LEAST_WIDTH: Length = Length::points(6);

/// Where a table stands: how far from the left, or in the middle or at the right.
fn place<'a>(layouts: &Layouts<'a>, of: &Layout<'a>) -> (Length, Alignment) {
    /// It takes a paragraph's place. Of others it says where on the page they are.
    const AS_PARAGRAPH: u8 = 4;
    const RIGHT: [u8; 2] = [3, 5];
    const CENTER: u8 = 9;
    match layouts.inherited(of, Layout::relation) {
        Some((_, at, _)) if RIGHT.contains(&at) => (Length::ZERO, Alignment::Right),
        Some((_, CENTER, _)) => (Length::ZERO, Alignment::Center),
        Some((AS_PARAGRAPH, _, x)) => (x, Alignment::Left),
        _ => (Length::ZERO, Alignment::Left),
    }
}
