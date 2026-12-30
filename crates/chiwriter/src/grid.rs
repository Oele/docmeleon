//! Things in rows and columns: formulas as text on one line, and tables.

use std::ops::Range;

use docmeleon_core::{Budget, Color, Error, Length};
use docmeleon_text::{
    Alignment, Block, Border, BorderKind, Cell, Formula, ParaProps, Paragraph, Row, Sides, Table,
};

use crate::flow::Flow;
use crate::model::{Grid, GridCell, Item, Pitch, RubberBand, pay};

/// Brackets, by the names of the bands for them: the left one and the right one.
const BRACKETS: &[(&[u8], &str)] = &[
    (b"Leftparen", "("),
    (b"Rightparen", ")"),
    (b"Left[", "["),
    (b"Right[", "]"),
    (b"Right]", "]"),
    (b"Left{", "{"),
    (b"Right}", "}"),
    (b"Leftfloor", "⌊"),
    (b"Rightfloor", "⌋"),
    (b"Leftceil", "⌈"),
    (b"Rightceil", "⌉"),
    (b"VDoubleH", "‖"),
    (b"VDoubleF", "‖"),
    (b"VBoldH", "|"),
    (b"VBoldF", "|"),
    (b"VNormalH", "|"),
    (b"VNormalF", "|"),
];

/// Signs that something is worked out over, by the names of the bands for them.
const SIGNS: &[(&[u8], &str)] =
    &[(b"Sum", "∑"), (b"Integral", "∫"), (b"Contour", "∮"), (b"Product", "∏"), (b"Union", "⋃")];

/// How deep things in things can be, for the limit of all is meant for more than text.
const DEEPEST: usize = 40;
const THIN: Length = Length::points(1);

fn by_name(list: &[(&[u8], &'static str)], name: &[u8]) -> Option<&'static str> {
    list.iter().find(|(own, _)| *own == name).map(|(_, sign)| *sign)
}

/// A thing of a formula with its parts, as text.
fn object(name: &str, parts: &[(&str, &str)]) -> String {
    let mut whole = Formula::default();
    if let Some(mut object) = Formula::named(name) {
        for (part, text) in parts {
            if let Some(mut part) = Formula::named(part) {
                (*text).clone_into(&mut part.text);
                object.take(part);
            }
        }
        whole.take(object);
    }
    whole.text
}

/// A superscript or a subscript by itself.
pub(crate) fn script(sign: char, text: &str) -> String {
    let (name, part) = if sign == '^' { ("sSup", "sup") } else { ("sSub", "sub") };
    object(name, &[("e", ""), (part, text)])
}

/// A grid as text on one line.
pub(crate) fn formula(flow: &mut Flow<'_>, grid: &Grid, depth: usize) -> Result<String, Error> {
    if depth > DEEPEST {
        flow.budget.depth(usize::MAX)?;
    }
    let columns = grid.columns.len();
    let mut texts = Vec::with_capacity(grid.rows);
    for row in 0..grid.rows {
        let mut cells = Vec::new();
        for column in 0..columns {
            let text = match grid.cell(row, column).filter(|cell| !cell.is_covered) {
                Some(cell) => flow.line(&cell.items, depth)?.trim().to_owned(),
                None => String::new(),
            };
            if !text.is_empty() {
                cells.push(text);
            }
        }
        texts.push(cells.join(", "));
    }
    let has_text = |rows: Range<usize>| texts[rows].iter().any(|text| !text.is_empty());
    let lines = |rows: Range<usize>| {
        let rows = texts[rows].iter().filter(|text| !text.is_empty());
        rows.map(String::as_str).collect::<Vec<_>>().join("; ")
    };
    let all = lines(0..grid.rows);

    let upright = |band: &&RubberBand| band.is_upright;
    if let Some(sign) = grid.bands.iter().find_map(|band| by_name(SIGNS, &band.name)) {
        let row = grid.bands.iter().find(upright).map_or(0, |band| band.from).min(grid.rows);
        let (above, below) = (lines(0..row), lines(row..grid.rows));
        return Ok(object("nary", &[("chr", sign), ("sub", &below), ("sup", &above)]));
    }
    if grid.bands.iter().any(|band| band.name == b"Vrootbar") {
        return Ok(object("rad", &[("e", &all)]));
    }
    // A line, a brace or an arrow across it.
    let lying = grid.bands.iter().filter(|band| !band.is_upright && band.at < grid.rows);
    let inner: Vec<&RubberBand> = lying.collect();
    let brackets = |is_left: bool| {
        let mut bands = grid.bands.iter().filter(upright);
        let band =
            bands.find(|band| if is_left { band.at == 0 } else { band.at + 1 == columns && band.at > 0 })?;
        by_name(BRACKETS, &band.name)
    };
    // One of a single column is on the side that it says.
    let alone = grid.bands.iter().find(upright).filter(|_| columns == 2);
    let is_right = |band: &RubberBand| band.name.starts_with(b"Right");
    let left = brackets(true).filter(|_| !alone.is_some_and(is_right));
    let right = brackets(false);
    if let ([band], None, None) = (&inner[..], left, right) {
        let at = band.at;
        let (is_above, is_below) = (has_text(0..at), has_text(at + 1..grid.rows));
        let (above, below) = (lines(0..at), lines(at + 1..grid.rows));
        let is_arrow = band.name.starts_with(b"--") || band.name.starts_with(b"<-");
        let is_brace = band.name.ends_with(b"{");
        return Ok(match (is_above, is_below) {
            (true, true) if is_brace && band.name.starts_with(b"Top") => {
                object("limUpp", &[("e", &below), ("lim", &above)])
            }
            (true, true) if is_brace => object("limLow", &[("e", &above), ("lim", &below)]),
            (true, true) => object("f", &[("num", &above), ("den", &below)]),
            (false, true) if is_arrow => object("acc", &[("chr", "\u{20d7}"), ("e", &below)]),
            (false, true) => object("bar", &[("pos", "top"), ("e", &below)]),
            (true, false) if is_arrow => object("acc", &[("chr", "\u{20ef}"), ("e", &above)]),
            _ => object("bar", &[("pos", "bot"), ("e", &above)]),
        });
    }
    let filled = texts.iter().filter(|text| !text.is_empty()).collect::<Vec<_>>();
    let inside = match (&grid.name[..], &filled[..]) {
        (b"Binomial", [above, below]) => object("f", &[("type", "nobar"), ("num", above), ("den", below)]),
        (b"TopStack", [above, below]) => object("limLow", &[("e", above), ("lim", below)]),
        (b"BotStack", [above, below]) => object("limUpp", &[("e", below), ("lim", above)]),
        _ => all,
    };
    if left.is_none() && right.is_none() {
        return Ok(inside);
    }
    Ok(format!("{}{inside}{}", left.unwrap_or_default(), right.unwrap_or_default()))
}

/// Whether a grid that has a line for itself is a table.
pub(crate) fn is_table(grid: &Grid) -> bool {
    grid.name == b"tab" || grid.name.starts_with(b"Table")
}

/// The rows of a grid as those of a table. The cells that lines run through are left out, and the lines go to the cells beside them.
pub(crate) fn rows(
    flow: &mut Flow<'_>,
    grid: &Grid,
    pitch: Pitch,
    left: Length,
    rows: &mut Vec<Row>,
) -> Result<(), Error> {
    let count = grid.columns.len();
    let is_line = |mut cells: Box<dyn Iterator<Item = &GridCell> + '_>| cells.all(|cell| cell.is_covered);
    let line_rows: Vec<bool> = (0..grid.rows)
        .map(|row| is_line(Box::new((0..count).filter_map(move |column| grid.cell(row, column)))))
        .collect();
    let line_columns: Vec<bool> = (0..count)
        .map(|column| is_line(Box::new((0..grid.rows).filter_map(move |row| grid.cell(row, column)))))
        .collect();
    flow.budget.work(grid.cells.len())?;
    let border = |name: &[u8]| {
        let has = |part: &[u8]| name.windows(part.len()).any(|own| own == part);
        let kind = if has(b"Double") { BorderKind::Double } else { BorderKind::Single };
        let width = if has(b"Bold") { THIN.scaled(3, 2) } else { THIN.scaled(1, 2) };
        (!has(b"Blank")).then_some(Border { kind, width, color: Color::Auto })
    };
    // The band that runs there, if there is one.
    let band = |budget: &mut Budget, is_upright: bool, at: usize, cell: usize| {
        budget.work(grid.bands.len())?;
        let mut bands = grid.bands.iter().filter(|band| band.is_upright == is_upright && band.at == at);
        Ok::<_, Error>(
            bands.find(|band| (band.from..=band.to).contains(&cell)).and_then(|band| border(&band.name)),
        )
    };
    let start = rows.len();
    for row in 0..grid.rows {
        if line_rows[row] {
            // It is under the row before, if it is not the first.
            let Some(before) = rows.last_mut() else { continue };
            let mut cells = before.cells.iter_mut();
            let mut column = 0;
            while column < count {
                if line_columns[column] && !line_columns.iter().all(|is_line| *is_line) {
                    column += 1;
                    continue;
                }
                let Some(cell) = cells.next() else { break };
                if let Some(border) = band(flow.budget, false, row, column)? {
                    cell.borders.bottom = Some(border);
                }
                column += 1;
            }
            continue;
        }
        let mut cells = Vec::new();
        let mut column = 0;
        while column < count {
            if line_columns[column] {
                column += 1;
                continue;
            }
            let Some(cell) = grid.cell(row, column) else { break };
            let taken = cell.joined.map_or(1, |(taken, _)| taken).min(count - column);
            let width: u32 = grid.columns[column..column + taken].iter().map(|column| column.width).sum();
            let mut borders = Sides::default();
            if column > 0 && line_columns[column - 1] {
                borders.left = band(flow.budget, true, column - 1, row)?;
            }
            if column + taken < count && line_columns[column + taken] {
                borders.right = band(flow.budget, true, column + taken, row)?;
            }
            if row > 0 && line_rows[row - 1] {
                borders.top = band(flow.budget, false, row - 1, column)?;
            }
            let align = cell.joined.map(|(_, align)| align).filter(u8::is_ascii_alphabetic);
            let alignment = match align.unwrap_or(grid.columns[column].align) {
                b'C' => Some(Alignment::Center),
                b'R' | b'D' => Some(Alignment::Right),
                _ => None,
            };
            let (inlines, _) = flow.inlines(&cell.items)?;
            pay::<Cell>(flow.budget, 1)?;
            pay::<Paragraph>(flow.budget, 1)?;
            let props = ParaProps { alignment, ..ParaProps::default() };
            let paragraph = Paragraph { props, inlines, ..Paragraph::default() };
            cells.push(Cell {
                width: pitch.columns(width.max(1) as usize),
                borders,
                blocks: vec![Block::Paragraph(paragraph)],
                ..Cell::default()
            });
            column += taken;
        }
        rows.push(Row { cells, left, ..Row::default() });
    }
    if rows.len() == start {
        // Nothing but a line.
        let width =
            pitch.columns(grid.columns.iter().map(|column| column.width).sum::<u32>().max(1) as usize);
        let mut cell =
            Cell { width, blocks: vec![Block::Paragraph(Paragraph::default())], ..Cell::default() };
        let first = grid.bands.iter().find(|band| !band.is_upright);
        cell.borders.bottom = first.and_then(|band| border(&band.name));
        rows.push(Row { cells: vec![cell], left, ..Row::default() });
    }
    Ok(())
}

/// The grid that a line consists of, if it is nothing else.
pub(crate) fn alone(line: &[Item]) -> Option<&Grid> {
    let mut grids = line.iter().filter(|item| {
        !matches!(item, Item::SoftEnd | Item::LineEnd)
            && !matches!(item, Item::Column(column) if column.is_blank() && column.over.is_empty())
    });
    match (grids.next(), grids.next()) {
        (Some(Item::Grid(grid)), None) => Some(grid),
        _ => None,
    }
}

/// Puts the rows that belong together in one table.
pub(crate) fn table(rows: Vec<Row>) -> Block {
    Block::Table(Table { rows })
}
