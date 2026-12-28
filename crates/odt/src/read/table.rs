//! Tables.

use docmeleon_core::{Color, Error, How, Length, What};
use docmeleon_packing::xml::{Element, Event, Node, Xml};
use docmeleon_text::{
    Alignment, Block, Border, Cell, CellJoin, Inline, InlineKind, Paragraph, Row, RowHeight, Sides, Table,
    VerticalAlign,
};

use super::Reader;
use super::pages::Turn;
use super::paras::{borders, padding};
use super::sheet::Family;
use super::story::Flow;
use crate::names::Of;
use crate::units::{self, HUNDRED};
use crate::write::has_text;

/// More columns than this are not looked at.
const MOST_COLUMNS: usize = 5000;

/// A table that is being read.
struct Grid {
    /// How wide it is as a whole, where it says that by the page.
    width: Option<Length>,
    /// How wide the columns are.
    widths: Vec<Length>,
    alignment: Alignment,
    left: Length,
    rows: Vec<Row>,
    /// Which cells of the row above go on down: by their first column, for how many rows, over how many columns, and what the
    /// document has of them.
    above: Vec<Option<(usize, usize, Cell)>>,
    is_heading: bool,
}

impl<'a> Reader<'a> {
    pub(super) fn table(
        &mut self,
        xml: &mut Xml<'a, Of>,
        element: &Element<'a, Of>,
        out: &mut Vec<Block>,
        flow: &mut Flow,
    ) -> Result<(), Error> {
        self.enter()?;
        let name = element.get("style-name");
        let mut is_break = self
            .sheet
            .find(Family::Table, name, |said| said.get_in(Of::Fo, "break-before").map(|text| text == "page"));
        if flow.is_on_pages() {
            let style = name.and_then(|name| self.sheet.style(Family::Table, name)).cloned();
            let master = style
                .as_ref()
                .and_then(|style| style.get("master-page-name"))
                .filter(|name| !name.is_empty());
            let number =
                self.sheet.find(Family::Table, name, |said| said.get("page-number").and_then(units::whole));
            let turn = Turn { master, number, is_break: is_break == Some(true) };
            is_break = Some(self.turn(out, turn)?);
        }
        let alignment = self.sheet.find(Family::Table, name, |said| {
            Some(match said.get_in(Of::Table, "align")? {
                "center" => Alignment::Center,
                "right" => Alignment::Right,
                _ => Alignment::Left,
            })
        });
        let margin = |side: &'static str| {
            let of = |said: &Node<Of>| {
                said.get_in(Of::Fo, side).or(said.get_in(Of::Fo, "margin")).and_then(units::length)
            };
            self.sheet.find(Family::Table, name, of).unwrap_or_default()
        };
        let left = margin("margin-left");
        let has_room = margin("margin-top") > Length::ZERO || margin("margin-bottom") > Length::ZERO;
        // It says how much it takes of the width that is there, or its alignment says that it takes all but its margins.
        let is_all = |said: &Node<Of>| Some(said.get_in(Of::Table, "align")? == "margins");
        let part = |said: &Node<Of>| said.get("rel-width").and_then(units::percent);
        let whole = if flow.is_on_pages() { self.whole_width() } else { None };
        let width = whole.and_then(|whole| match self.sheet.find(Family::Table, name, is_all) {
            Some(true) => Some(whole - left - margin("margin-right")),
            _ => self.sheet.find(Family::Table, name, part).map(|part| whole.scaled(part, HUNDRED)),
        });
        if has_room {
            self.lose(What::Table, How::Approximated);
        }
        let mut grid = Grid {
            width,
            widths: Vec::new(),
            alignment: alignment.unwrap_or_default(),
            left,
            rows: Vec::new(),
            above: Vec::new(),
            is_heading: false,
        };
        let kept = flow.go_in();
        self.rows(xml, name, &mut grid, flow)?;
        flow.go_out(kept);
        let mut rows = grid.rows;
        for cell in rows.last_mut().iter_mut().flat_map(|row| &mut row.cells) {
            // There is nothing below that it could be one with.
            if cell.join == CellJoin::First {
                cell.join = CellJoin::None;
            }
        }
        if is_break == Some(true)
            && let Some(Block::Paragraph(first)) =
                rows.first_mut().and_then(|row| row.cells.first_mut()?.blocks.first_mut())
        {
            first.props.page_break_before = Some(true);
        }
        if rows.is_empty() {
            self.lose(What::Table, How::Dropped);
        } else if let Some(Block::Table(before)) = out.last_mut() {
            // In a document tables that touch are one.
            before.rows.append(&mut rows);
        } else {
            out.push(Block::Table(Table { rows }));
        }
        self.leave();
        Ok(())
    }

    /// The columns and rows in a table, or in a part of one.
    fn rows(
        &mut self,
        xml: &mut Xml<'a, Of>,
        table: Option<&str>,
        grid: &mut Grid,
        flow: &mut Flow,
    ) -> Result<(), Error> {
        while let Some(event) = xml.next() {
            let element = match event {
                Event::Start(element) => element,
                Event::End => break,
                Event::Text(_) => continue,
            };
            self.budget.work(10)?;
            match element.name {
                "table-column" if element.of == Of::Table => {
                    xml.skip();
                    self.column(&element, grid)?;
                }
                "table-header-rows" => {
                    let before = std::mem::replace(&mut grid.is_heading, true);
                    self.rows(xml, table, grid, flow)?;
                    grid.is_heading = before;
                }
                "table-columns"
                | "table-header-columns"
                | "table-column-group"
                | "table-rows"
                | "table-row-group" => {
                    self.rows(xml, table, grid, flow)?;
                }
                "table-row" => {
                    if grid.rows.is_empty() {
                        self.finish_columns(table, grid);
                    }
                    self.row(xml, &element, table, grid, flow)?;
                }
                _ => xml.skip(),
            }
        }
        Ok(())
    }

    fn column(&mut self, element: &Element<Of>, grid: &mut Grid) -> Result<(), Error> {
        let count = element.get("number-columns-repeated").and_then(units::whole).unwrap_or(1) as usize;
        let count = count.min(MOST_COLUMNS - grid.widths.len().min(MOST_COLUMNS));
        let name = element.get("style-name");
        let width =
            self.sheet.find(Family::Column, name, |said| said.get("column-width").and_then(units::length));
        // One that is only a part of the table's width is below nothing until that is known.
        let part = self.sheet.find(Family::Column, name, |said| {
            said.get("rel-column-width")?
                .trim()
                .strip_suffix('*')?
                .parse::<i64>()
                .ok()
                .map(|part| part.clamp(0, 1 << 30))
        });
        let width = width.map_or(Length::from_smallest(-part.unwrap_or(0)), |width| width.max(Length::ZERO));
        self.budget.memory(count * size_of::<Length>())?;
        grid.widths.extend(std::iter::repeat_n(width, count));
        Ok(())
    }

    /// Gives columns whose width is a part of the table's their width.
    fn finish_columns(&mut self, table: Option<&str>, grid: &mut Grid) {
        let parts: i64 = grid.widths.iter().map(|width| -width.smallest().min(0)).sum();
        let absolute = grid.widths.iter().filter(|width| **width > Length::ZERO);
        let known = absolute.fold(Length::ZERO, |sum, width| sum + *width);
        if parts == 0 {
            // The part of the page goes before the widths, but for what comes of rounding them.
            if let Some(all) = grid
                .width
                .filter(|all| *all > Length::ZERO && (*all - known).max(known - *all).scaled(200, 1) > *all)
                && known > Length::ZERO
            {
                for width in &mut grid.widths {
                    *width = width.scaled(all.smallest(), known.smallest());
                }
            }
            return;
        }
        let width = self.sheet.find(Family::Table, table, |said| said.get("width").and_then(units::length));
        let part =
            self.sheet.find(Family::Table, table, |said| said.get("rel-width").and_then(units::percent));
        let all = grid.width.or(width).unwrap_or_else(|| {
            let page = self.text_width() - grid.left;
            part.map_or(page, |part| page.scaled(part, HUNDRED))
        });
        for width in &mut grid.widths {
            if *width <= Length::ZERO {
                *width = (all - known).max(Length::ZERO).scaled(-width.smallest(), parts);
            }
        }
    }

    fn row(
        &mut self,
        xml: &mut Xml<'a, Of>,
        element: &Element<'a, Of>,
        table: Option<&str>,
        grid: &mut Grid,
        flow: &mut Flow,
    ) -> Result<(), Error> {
        let style = element.get("style-name");
        let get = |name: &'static str| {
            self.sheet.find(Family::Row, style, |said| said.get(name).and_then(units::length))
        };
        let height = match (get("row-height"), get("min-row-height")) {
            (Some(height), _) if height > Length::ZERO => RowHeight::Exactly(height),
            (_, Some(height)) if height > Length::ZERO => RowHeight::AtLeast(height),
            _ => RowHeight::Auto,
        };
        let together = self.sheet.find(Family::Row, style, |said| {
            said.get_in(Of::Fo, "keep-together").map(|text| text == "always")
        });
        let mut row = Row {
            alignment: grid.alignment,
            left: grid.left,
            height,
            heading: grid.is_heading,
            keep_together: together.unwrap_or(false),
            ..Row::default()
        };
        let fill = self
            .sheet
            .find(Family::Row, style, |said| said.get_in(Of::Fo, "background-color").and_then(units::color));
        let fill = fill.filter(|fill| *fill != Color::Auto).or_else(|| {
            self.sheet.find(Family::Table, table, |said| {
                said.get_in(Of::Fo, "background-color").and_then(units::color)
            })
        });
        let (mut at, mut rooms) = (0, Vec::new());
        // Up to where the last cell goes.
        let mut covered = 0;
        let mut below: Vec<Option<(usize, usize, Cell)>> = Vec::new();
        while let Some(event) = xml.next() {
            let element = match event {
                Event::Start(element) => element,
                Event::End => break,
                Event::Text(_) => continue,
            };
            self.budget.work(10)?;
            let is_covered = element.name == "covered-table-cell";
            if !is_covered && element.name != "table-cell" {
                xml.skip();
                continue;
            }
            let whole = |name: &str| element.get(name).and_then(units::whole).unwrap_or(1).max(1) as usize;
            let mut blocks = Vec::new();
            self.blocks(xml, &mut blocks, flow)?;
            if is_covered {
                for _ in 0..whole("number-columns-repeated").min(MOST_COLUMNS) {
                    let above = grid.above.get_mut(at).and_then(Option::take).filter(|_| at >= covered);
                    if let Some((rows, columns, cell)) = above {
                        covered = at + columns;
                        self.budget.memory(size_of::<Cell>() + size_of::<Block>())?;
                        let cell = Cell { join: CellJoin::WithAbove, ..cell };
                        if rows > 1 {
                            set(&mut below, at, (rows - 1, columns, cell.clone()));
                        }
                        let blocks = vec![Block::Paragraph(Paragraph::default())];
                        row.cells.push(Cell { blocks, ..cell });
                    }
                    at += 1;
                }
                if has_text(&blocks) {
                    // No program shows it.
                    self.lose(What::Table, How::Dropped);
                }
                continue;
            }
            let columns = whole("number-columns-spanned").min(MOST_COLUMNS);
            let rows = whole("number-rows-spanned");
            let (cell, room) = self.cell(&element, columns, at, grid, fill);
            if blocks.is_empty() {
                blocks.push(Block::Paragraph(Paragraph::default()));
            }
            let times = whole("number-columns-repeated").min(MOST_COLUMNS);
            for _ in 0..times {
                self.budget.memory(size_of::<Cell>() + size_of::<Block>())?;
                let width = width_of(&grid.widths, at, columns);
                let join = if rows > 1 { CellJoin::First } else { CellJoin::None };
                let cell = Cell { width, join, ..cell.clone() };
                if rows > 1 {
                    set(&mut below, at, (rows - 1, columns, cell.clone()));
                }
                if times > 1 {
                    // One that is there more than once has mostly nothing in it.
                    self.budget.memory(blocks.len() * 1000)?;
                }
                rooms.push(room);
                row.cells.push(Cell { blocks: blocks.clone(), ..cell });
                if times > 1 && without_notes(&mut blocks) {
                    self.lose(What::Note, How::Approximated);
                }
                covered = at + columns;
                at += 1;
            }
        }
        grid.above = below;
        // Where all cells began above, it is as there.
        let above = grid.rows.last().map(|row| row.padding);
        row.padding = rooms.first().copied().or(above).unwrap_or_default();
        // The document has one room for all cells of a row.
        if rooms.iter().any(|room| *room != row.padding) {
            self.lose(What::Table, How::Approximated);
        }
        let times = element.get("number-rows-repeated").and_then(units::whole).unwrap_or(1).max(1) as usize;
        if row.cells.is_empty() {
            self.lose(What::Table, How::Dropped);
            return Ok(());
        }
        let mut copy = (times > 1).then(|| row.clone());
        let mut has_notes = false;
        for cell in copy.iter_mut().flat_map(|copy| &mut copy.cells) {
            has_notes |= without_notes(&mut cell.blocks);
        }
        if has_notes {
            self.lose(What::Note, How::Approximated);
        }
        self.budget.memory(size_of::<Row>())?;
        grid.rows.push(row);
        for copy in copy.iter().flat_map(|copy| std::iter::repeat_n(copy, times - 1)) {
            self.budget.memory(copy.cells.len() * (size_of::<Cell>() + 1000) + size_of::<Row>())?;
            grid.rows.push(copy.clone());
        }
        Ok(())
    }

    /// A cell without its text, and the room in it.
    fn cell(
        &mut self,
        element: &Element<Of>,
        columns: usize,
        at: usize,
        grid: &Grid,
        fill: Option<Color>,
    ) -> (Cell, Sides<Length>) {
        let style = element.get("style-name");
        let find = |get: &dyn Fn(&Node<'a, Of>) -> Option<Option<Border>>| {
            self.sheet.find(Family::Cell, style, get).flatten()
        };
        let borders = Sides {
            top: find(&|said| borders(said).top),
            right: find(&|said| borders(said).right),
            bottom: find(&|said| borders(said).bottom),
            left: find(&|said| borders(said).left),
        };
        let room = |get: &dyn Fn(&Node<'a, Of>) -> Option<Length>| {
            self.sheet.find(Family::Cell, style, get).unwrap_or_default()
        };
        let rooms: Sides<Length> = Sides {
            top: room(&|said| padding(said).top),
            right: room(&|said| padding(said).right),
            bottom: room(&|said| padding(said).bottom),
            left: room(&|said| padding(said).left),
        };
        let own = self
            .sheet
            .find(Family::Cell, style, |said| said.get_in(Of::Fo, "background-color").and_then(units::color));
        let align = self.sheet.find(Family::Cell, style, |said| {
            Some(match said.get("vertical-align")? {
                "middle" => VerticalAlign::Middle,
                "bottom" => VerticalAlign::Bottom,
                _ => VerticalAlign::Top,
            })
        });
        let cell = Cell {
            width: width_of(&grid.widths, at, columns),
            borders,
            fill: own.filter(|own| *own != Color::Auto).or(fill).unwrap_or_default(),
            align: align.unwrap_or_default(),
            ..Cell::default()
        };
        (cell, rooms)
    }
}

/// How wide a cell is that goes over some columns.
fn width_of(widths: &[Length], at: usize, columns: usize) -> Length {
    let over = widths.get(at..widths.len().min(at.saturating_add(columns))).unwrap_or_default();
    over.iter().fold(Length::ZERO, |sum, width| sum + *width)
}

fn set<T: Clone>(all: &mut Vec<Option<T>>, at: usize, one: T) {
    if all.len() <= at {
        all.resize(at + 1, None);
    }
    all[at] = Some(one);
}

/// Takes out the notes, for a note belongs to one place, also where a cell is there more than once. Whether there were any.
fn without_notes(blocks: &mut [Block]) -> bool {
    fn inlines(all: &mut Vec<Inline>) -> bool {
        let mut has_notes = false;
        all.retain_mut(|inline| {
            if let InlineKind::Field(field) = &mut inline.kind {
                has_notes |= inlines(&mut field.result);
            }
            let is_note = matches!(inline.kind, InlineKind::Note(_));
            has_notes |= is_note;
            !is_note
        });
        has_notes
    }
    let mut has_notes = false;
    for block in blocks {
        match block {
            Block::Paragraph(p) => has_notes |= inlines(&mut p.inlines),
            Block::Table(table) => {
                for cell in table.rows.iter_mut().flat_map(|row| &mut row.cells) {
                    has_notes |= without_notes(&mut cell.blocks);
                }
            }
        }
    }
    has_notes
}
