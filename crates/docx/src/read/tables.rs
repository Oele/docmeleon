//! Tables (ECMA-376 part 1, 17.4): where their cells stand, and the lines, colours and looks that these get from the table's style
//! (17.7.6), from the table and from what they say themselves.
//!
//! Word keeps the lines and colours of a whole table, of its first row, of every second row and so on apart. In the model each
//! cell has its own.

use std::collections::HashMap;
use std::rc::Rc;

use docmeleon_core::{Budget, Color, Error, How, Length, Unit, What};
use docmeleon_text::{Alignment, Border, Cell, CellJoin, Row, RowHeight, Sides, VerticalAlign};
use docmeleon_word::Lost;
use docmeleon_word::read::chars::Chars;
use docmeleon_word::read::paras::Paras;
use docmeleon_word::read::styles::Look;

use super::events::Events;
use super::properties::{Names, border, measure, read_paras, shading};
use crate::names::{Element, Node, Of, has, is_on, val, val_of};

/// How far a style that is based on others is followed.
const DEEPEST: usize = 50;
/// Columns in a table; Word has at most 63.
const MOST_COLUMNS: usize = 1000;
/// The widest and highest that anything may be.
const FARTHEST: Length = Length::twips(1_000_000);
/// The narrowest column that is made up for one that has no width.
const NARROWEST: Length = Length::twips(360);
/// The room between a cell's side and its text without a word on it (17.4.42).
const ROOM: Length = Length::twips(115);

/// The parts of a table that a style can have looks for. Of two that a cell is in, the later one counts.
const REGIONS: [&str; 13] = [
    "wholeTable",
    "band1Vert",
    "band2Vert",
    "band1Horz",
    "band2Horz",
    "firstCol",
    "lastCol",
    "firstRow",
    "lastRow",
    "neCell",
    "nwCell",
    "seCell",
    "swCell",
];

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
    /// The room in the cells above, at the right of, below and at the left of the text.
    room: [Option<Length>; 4],
    indent: Option<Length>,
    alignment: Option<Alignment>,
}

/// The styles of tables, each with the one that it is based on.
#[derive(Debug, Default)]
pub(super) struct TableStyles {
    known: HashMap<String, (Option<String>, Style)>,
    /// That of a table which names none.
    default: Option<String>,
    /// The looks that text has got from them so far, by style and by the parts that a cell is in.
    looks: HashMap<(Option<String>, u32), Rc<Look>>,
}

impl TableStyles {
    /// Takes a `w:style` of a table.
    pub(super) fn add(&mut self, id: &str, node: &Node, names: &mut Names, lost: &mut Lost) {
        let mut style = Style::default();
        let text = |node: &Node, names: &mut Names, lost: &mut Lost| {
            let chars = node.child("rPr").map(|n| names.chars(n, lost)).unwrap_or_default();
            (chars, node.child("pPr").map(|n| read_paras(n, lost)).unwrap_or_default())
        };
        if let Some(table) = node.child("tblPr") {
            style.parts[0].lines = lines(table.child("tblBorders"), lost);
            style.parts[0].fill = table.child("shd").and_then(|n| shading(n));
            style.room = room(table.child("tblCellMar"));
            style.indent = indent(table);
            style.alignment = alignment(table);
            let band = |name: &str| val_of(table, name)?.trim().parse().ok().filter(|&n| n > 0);
            style.bands = [band("tblStyleRowBandSize"), band("tblStyleColBandSize")];
        }
        if let Some(cell) = node.child("tcPr") {
            style.parts[0].fill = cell.child("shd").and_then(|n| shading(n)).or(style.parts[0].fill);
        }
        (style.parts[0].chars, style.parts[0].paras) = text(node, names, lost);
        for node in node.children.iter().filter(|n| n.is(Of::Word, "tblStylePr")) {
            let Some(k) = node.get("type").and_then(|of| REGIONS.iter().position(|r| *r == of)) else {
                continue;
            };
            let part = &mut style.parts[k];
            for (of, borders) in [("tblPr", "tblBorders"), ("tcPr", "tcBorders")] {
                let Some(of) = node.child(of) else { continue };
                put_over(&mut part.lines, &lines(of.child(borders), lost));
                part.fill = of.child("shd").and_then(|n| shading(n)).or(part.fill);
            }
            let (chars, paras) = text(node, names, lost);
            (part.chars, part.paras) = (chars.over(&part.chars), paras.over(&part.paras));
        }
        if has(node, "default") {
            self.default = Some(id.to_owned());
        }
        let based_on = val_of(node, "basedOn").map(str::to_owned);
        self.known.insert(id.to_owned(), (based_on, style));
    }

    /// A style with all that it has from those it is based on, and its name.
    fn whole(&self, id: Option<&str>) -> (Option<String>, Style) {
        let mut chain = Vec::new();
        let named = id.filter(|id| self.known.contains_key(*id)).or(self.default.as_deref());
        let mut next = named;
        while let Some((based_on, style)) =
            next.and_then(|id| self.known.get(id)).filter(|_| chain.len() < DEEPEST)
        {
            chain.push(style);
            next = based_on.as_deref();
        }
        let mut whole = Style::default();
        for style in chain.into_iter().rev() {
            for (part, over) in whole.parts.iter_mut().zip(&style.parts) {
                put_over(&mut part.lines, &over.lines);
                part.fill = over.fill.or(part.fill);
                (part.chars, part.paras) = (over.chars.over(&part.chars), over.paras.over(&part.paras));
            }
            whole.bands = [0, 1].map(|k| style.bands[k].or(whole.bands[k]));
            whole.room = [0, 1, 2, 3].map(|side| style.room[side].or(whole.room[side]));
            whole.indent = style.indent.or(whole.indent);
            whole.alignment = style.alignment.or(whole.alignment);
        }
        (named.map(str::to_owned), whole)
    }
}

fn put_over(lines: &mut Lines, over: &Lines) {
    lines.iter_mut().zip(over).for_each(|(line, over)| *line = over.or(*line));
}

/// The lines in a `w:tblBorders` or `w:tcBorders`.
fn lines(node: Option<&Node>, lost: &mut Lost) -> Lines {
    let Some(node) = node else { return Lines::default() };
    let mut own = Lost::new();
    let line = |names: [&str; 2]| {
        let node = names.iter().find_map(|name| node.child(name))?;
        val(node)?;
        Some(border(node, &mut own))
    };
    let lines =
        [["top"; 2], ["right", "end"], ["bottom"; 2], ["left", "start"], ["insideH"; 2], ["insideV"; 2]]
            .map(line);
    let is_crossed = ["tl2br", "tr2bl"]
        .iter()
        .any(|name| node.child(name).is_some_and(|n| !matches!(val(n), Some("nil" | "none") | None)));
    if !own.is_empty() || is_crossed {
        lost.push((What::Table, How::Approximated));
    }
    lines
}

/// The room in cells between the lines and the text, of a `w:tblCellMar` or `w:tcMar`.
fn room(node: Option<&Node>) -> [Option<Length>; 4] {
    let side = |names: [&str; 2]| {
        let side = names.iter().find_map(|name| node?.child(name))?;
        Some(width(side, Length::ZERO).unwrap_or_default())
    };
    [["top"; 2], ["right", "end"], ["bottom"; 2], ["left", "start"]].map(side)
}

fn alignment(node: &Node) -> Option<Alignment> {
    Some(match val_of(node, "jc")? {
        "center" => Alignment::Center,
        "right" | "end" => Alignment::Right,
        _ => Alignment::Left,
    })
}

fn indent(node: &Node) -> Option<Length> {
    node.child("tblInd")
        .filter(|n| !matches!(n.get("type"), Some("pct" | "auto" | "nil")))?
        .get("w")
        .and_then(measure)
}

/// A width; `whole` is what a percentage is one of. None if it is up to the program.
fn width(node: &Element, whole: Length) -> Option<Length> {
    const PARTS: i64 = 1000;
    let value = node.get("w")?.trim();
    // So many thousandths, of which so many are all of it.
    let part = |value: &str, all: i64| {
        let n = measure(value)?.in_units(Unit::per_inch(1440 * PARTS as u32));
        Some(whole.scaled(n.clamp(0, 100 * all * PARTS), all * PARTS))
    };
    let width = match (node.get("type"), value.strip_suffix('%')) {
        (Some("auto" | "nil"), _) => return None,
        (_, Some(n)) => part(n, 100)?,
        // Fiftieths of a percent.
        (Some("pct"), None) => part(value, 5000)?,
        _ => measure(value)?,
    };
    (width > Length::ZERO).then_some(width.min(FARTHEST))
}

/// What a cell says itself.
#[derive(Debug, Default)]
struct RawCell {
    span: usize,
    width: Option<Length>,
    goes_down: bool,
    /// The older way to join cells, each of which is still there: this one goes on the one before.
    goes_across: bool,
    lines: Lines,
    fill: Option<Color>,
    align: VerticalAlign,
    /// The room between its lines and its text, as in [`Style::room`].
    room: [Option<Length>; 4],
}

#[derive(Debug, Default)]
struct RawRow {
    before: usize,
    height: RowHeight,
    keep_together: bool,
    heading: bool,
    is_gone: bool,
    alignment: Option<Alignment>,
    lines: Lines,
    cells: Vec<RawCell>,
}

/// A row whose text is yet to come.
#[derive(Debug, Default)]
pub(super) struct Planned {
    pub(super) row: Row,
    /// What the table says of the text in each cell.
    pub(super) looks: Vec<Rc<Look>>,
    /// Those that go on the one before them.
    pub(super) goes_across: Vec<bool>,
    /// A tracked change took it out.
    pub(super) is_gone: bool,
    /// Its cells go from right to left.
    pub(super) is_backward: bool,
}

/// What a table says of itself.
#[derive(Debug)]
struct About {
    lines: Lines,
    fill: Option<Color>,
    room: [Option<Length>; 4],
    indent: Option<Length>,
    alignment: Option<Alignment>,
    wanted: Option<Length>,
    /// Which parts of the style it wants: the first row, the last row, the first and the last column, bands of rows and of columns.
    look: [bool; 6],
    style: Option<String>,
    is_backward: bool,
}

/// Looks through a table that has just started, up to its end. The text around it is `column` wide. Those of files from before Word
/// 2013 stand out at the left by the room in their cells (`is_out`).
pub(super) fn plan(
    mut xml: Events,
    styles: &mut TableStyles,
    column: Length,
    is_out: bool,
    lost: &mut Lost,
    budget: &mut Budget,
) -> Result<Vec<Planned>, Error> {
    let mut grid: Vec<Length> = Vec::new();
    let mut rows: Vec<RawRow> = Vec::new();
    let mut own = About {
        lines: Lines::default(),
        fill: None,
        room: [None; 4],
        indent: None,
        alignment: None,
        wanted: None,
        look: [false, false, false, false, true, true],
        style: None,
        is_backward: false,
    };
    let start = xml.place();
    xml.each(|xml, e| match e.name {
        "tblPr" => about(&xml.node(e), column, &mut own, lost),
        "tblGrid" => {
            let node = xml.node(e);
            let columns = node.children.iter().filter(|n| n.is(Of::Word, "gridCol")).take(MOST_COLUMNS);
            let width = |n: &Node| n.get("w").and_then(measure).unwrap_or_default().max(Length::ZERO);
            grid = columns.map(width).collect();
        }
        "tr" => rows.push(raw_row(xml, column, lost)),
        "tbl" | "p" => xml.skip(),
        _ => {}
    });
    let cells: usize = rows.iter().map(|row| row.cells.len() + row.before).sum();
    // All of it is gone through for each table that it is in, and that takes longer than what is counted elsewhere.
    budget.work(4 * (xml.place() - start))?;
    budget
        .memory(cells * (size_of::<RawCell>() + size_of::<Cell>()) + rows.len() * 2 * size_of::<Planned>())?;

    let (named, style) = styles.whole(own.style.as_deref());
    let edges = edges(grid, &rows, own.wanted, column);
    let count = edges.len() - 1;
    let last = rows.len().saturating_sub(1);
    let room = [Length::ZERO, ROOM, Length::ZERO, ROOM];
    let room = [0, 1, 2, 3].map(|side| own.room[side].or(style.room[side]).unwrap_or(room[side]));
    let aligned = own.alignment.or(style.alignment);
    let out = if is_out { room[3] } else { Length::ZERO };
    let left = own.indent.or(style.indent).unwrap_or_default() - out;
    let mut planned: Vec<Planned> = Vec::with_capacity(rows.len());
    let mut has_other_room = false;
    // Where the cells of the last row begin and end, by the grid.
    let mut above: Vec<(usize, usize)> = Vec::new();
    for (r, row) in rows.into_iter().enumerate() {
        budget.work(row.cells.len().saturating_mul(REGIONS.len()))?;
        let mut to = row.before.min(count);
        let (padding, is_same) = padding(&row, room);
        has_other_room |= !is_same;
        let mut new = Planned {
            row: Row {
                alignment: row.alignment.or(aligned).unwrap_or_default(),
                left: left + edges[to],
                height: row.height,
                padding,
                heading: row.heading,
                keep_together: row.keep_together,
                cells: Vec::with_capacity(row.cells.len()),
            },
            is_gone: row.is_gone,
            is_backward: own.is_backward,
            ..Planned::default()
        };
        let cells = row.cells.len();
        let mut places = Vec::with_capacity(cells);
        for (c, cell) in row.cells.into_iter().enumerate() {
            let from = to;
            to = (from + cell.span).min(count);
            places.push((from, to));
            let place = Place {
                row: (r, last),
                column: from,
                ends: (from == 0, c + 1 == cells),
                look: own.look,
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
            let whole = place.sides(0).unwrap_or([true; 4]);
            sides = pick(&own.lines, whole, sides);
            sides = pick(&row.lines, whole, sides);
            let [top, right, bottom, left] =
                [0, 1, 2, 3].map(|side| cell.lines[side].or(sides[side]).flatten());
            let join = match above.binary_search(&(from, to)) {
                Ok(at) if cell.goes_down && from < to => join(&mut planned, at),
                _ => CellJoin::None,
            };
            new.row.cells.push(Cell {
                width: edges[to] - edges[from],
                join,
                borders: docmeleon_text::Sides { top, right, bottom, left },
                fill: cell.fill.or(own.fill).or(fill).unwrap_or_default(),
                align: cell.align,
                blocks: Vec::new(),
            });
            new.goes_across.push(cell.goes_across && c > 0);
            new.looks.push(styles.look(&named, mask, &style, budget)?);
        }
        if !new.is_gone {
            above = places;
        }
        planned.push(new);
    }
    if has_other_room {
        lost.push((What::Table, How::Approximated));
    }
    Ok(planned)
}

/// The room around the text in the cells of a row, and whether it is the same in all of them, as it is in the model. `room` is that
/// of the table.
fn padding(row: &RawRow, room: [Length; 4]) -> (Sides<Length>, bool) {
    let of = |cell: &RawCell| [0, 1, 2, 3].map(|side| cell.room[side].unwrap_or(room[side]));
    let own = row.cells.first().map_or(room, of);
    let [top, right, bottom, left] = own;
    (Sides { top, right, bottom, left }, row.cells.iter().all(|cell| of(cell) == own))
}

/// Joins a cell with the one at this place in the last row that is there.
fn join(planned: &mut [Planned], at: usize) -> CellJoin {
    let above = planned.iter_mut().rfind(|row| !row.is_gone).and_then(|row| row.row.cells.get_mut(at));
    match above {
        Some(above) => {
            if above.join == CellJoin::None {
                above.join = CellJoin::First;
            }
            CellJoin::WithAbove
        }
        None => CellJoin::None,
    }
}

impl TableStyles {
    /// What a style says of text in these parts of a table.
    fn look(
        &mut self,
        named: &Option<String>,
        mask: u32,
        style: &Style,
        budget: &mut Budget,
    ) -> Result<Rc<Look>, Error> {
        let key = (named.clone(), mask);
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

fn about(node: &Node, column: Length, own: &mut About, lost: &mut Lost) {
    own.style = val_of(node, "tblStyle").map(str::to_owned);
    own.lines = lines(node.child("tblBorders"), lost);
    own.fill = node.child("shd").and_then(|n| shading(n));
    own.room = room(node.child("tblCellMar"));
    own.indent = indent(node);
    own.alignment = alignment(node);
    own.wanted = node.child("tblW").and_then(|n| width(n, column));
    own.look = node.child("tblLook").map_or(own.look, |n| which(n));
    own.is_backward = node.child("bidiVisual").is_some_and(|n| is_on(n));
    // One that stands beside the text.
    if node.child("tblpPr").is_some() || node.child("tblCellSpacing").is_some() {
        lost.push((What::Table, How::Approximated));
    }
    if ["tblCaption", "tblDescription"]
        .iter()
        .any(|name| val_of(node, name).is_some_and(|v| !v.trim().is_empty()))
    {
        lost.push((What::Description, How::Dropped));
    }
    if node.child("tblPrChange").is_some() {
        lost.push((What::Revision, How::Dropped));
    }
}

fn raw_row(xml: &mut Events, column: Length, lost: &mut Lost) -> RawRow {
    let mut row = RawRow::default();
    xml.each(|xml, e| match e.name {
        "trPr" => {
            let node = xml.node(e);
            let number = |name: &str| val_of(&node, name)?.trim().parse::<usize>().ok();
            row.before = number("gridBefore").unwrap_or(0).min(MOST_COLUMNS);
            row.is_gone = node.child("del").is_some();
            let [is_whole, is_heading] =
                ["cantSplit", "tblHeader"].map(|name| node.child(name).is_some_and(|n| is_on(n)));
            (row.keep_together, row.heading) = (is_whole, is_heading);
            row.alignment = alignment(&node);
            let height = node.child("trHeight").filter(|n| n.get("hRule") != Some("auto"));
            let high = height.and_then(|n| val(n)).and_then(measure).unwrap_or_default();
            row.height = match height.and_then(|n| n.get("hRule")) {
                _ if high <= Length::ZERO => RowHeight::Auto,
                Some("exact") => RowHeight::Exactly(high),
                _ => RowHeight::AtLeast(high),
            };
        }
        "tblPrEx" => row.lines = lines(xml.node(e).child("tblBorders"), lost),
        "tc" => {
            let cell = raw_cell(xml, column, lost);
            if row.cells.len() < MOST_COLUMNS {
                row.cells.push(cell);
            }
        }
        "tbl" | "p" => xml.skip(),
        _ => {}
    });
    row
}

fn raw_cell(xml: &mut Events, column: Length, lost: &mut Lost) -> RawCell {
    let mut cell = RawCell { span: 1, ..RawCell::default() };
    xml.each(|xml, e| match e.name {
        "tcPr" => {
            let node = xml.node(e);
            let span = val_of(&node, "gridSpan").and_then(|n| n.trim().parse().ok());
            cell.span = span.unwrap_or(1).clamp(1, MOST_COLUMNS);
            cell.width = node.child("tcW").and_then(|n| width(n, column));
            cell.goes_down = node.child("vMerge").is_some_and(|n| val(n) != Some("restart"));
            cell.goes_across = node.child("hMerge").is_some_and(|n| val(n) != Some("restart"));
            cell.lines = lines(node.child("tcBorders"), lost);
            cell.fill = node.child("shd").and_then(|n| shading(n));
            cell.align = match val_of(&node, "vAlign") {
                Some("center") => VerticalAlign::Middle,
                Some("bottom") => VerticalAlign::Bottom,
                _ => VerticalAlign::Top,
            };
            cell.room = room(node.child("tcMar"));
            if val_of(&node, "textDirection").is_some_and(|way| !matches!(way, "lrTb" | "tb")) {
                lost.push((What::Table, How::Approximated));
            }
        }
        _ => xml.skip(),
    });
    cell
}

/// Which parts of the style a table wants, by its `w:tblLook`.
fn which(node: &Element) -> [bool; 6] {
    let bits = val(node).and_then(|v| u32::from_str_radix(v.trim(), 16).ok()).unwrap_or(0);
    let said = |name: &str, bit: u32| match node.get(name) {
        Some(value) => matches!(value, "1" | "true" | "on"),
        None => bits & bit != 0,
    };
    [
        said("firstRow", 0x20),
        said("lastRow", 0x40),
        said("firstColumn", 0x80),
        said("lastColumn", 0x100),
        !said("noHBand", 0x200),
        !said("noVBand", 0x400),
    ]
}

/// Where a cell is in its table.
struct Place {
    /// Its row, and the last one.
    row: (usize, usize),
    /// Its first column.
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
        match REGIONS[region] {
            "wholeTable" => Some([row == 0, end, row == last, first]),
            "band1Vert" | "band2Vert" => {
                let (which, left, right) = of_column?;
                (which == region - 1).then_some([row == 0, right || end, row == last, left])
            }
            "band1Horz" | "band2Horz" => {
                let (which, top, bottom) = of_row?;
                (which == region - 3).then_some([top, end, bottom || row == last, first])
            }
            "firstCol" => in_first.then_some([row == 0, true, row == last, true]),
            "lastCol" => in_last.then_some([row == 0, true, row == last, true]),
            "firstRow" => in_first_row.then_some([true, end, true, first]),
            "lastRow" => in_last_row.then_some([true, end, true, first]),
            "neCell" => (in_first_row && in_last).then_some(all),
            "nwCell" => (in_first_row && in_first).then_some(all),
            "seCell" => (in_last_row && in_last).then_some(all),
            _ => (in_last_row && in_first).then_some(all),
        }
    }
}

/// The lines of a cell by those of a part of the table it is in, over the ones it has.
fn pick(lines: &Lines, sides: [bool; 4], under: [Option<Line>; 4]) -> [Option<Line>; 4] {
    [0, 1, 2, 3].map(|side| lines[if sides[side] { side } else { 4 + side % 2 }].or(under[side]))
}

/// Where the table's columns begin and end, from its left side.
fn edges(grid: Vec<Length>, rows: &[RawRow], wanted: Option<Length>, column: Length) -> Vec<Length> {
    let of_row = |row: &RawRow| row.before + row.cells.iter().map(|c| c.span).sum::<usize>();
    let count = rows.iter().map(of_row).max().unwrap_or(0).max(grid.len()).clamp(1, 2 * MOST_COLUMNS);
    let mut said = vec![Length::ZERO; count];
    for row in rows {
        let mut at = row.before;
        for cell in &row.cells {
            if let (1, Some(width), Some(of)) =
                (cell.span, cell.width, said.get_mut(at).filter(|w| **w == Length::ZERO))
            {
                *of = width;
            }
            at += cell.span;
        }
    }
    let mut widths = grid;
    widths.resize(count, Length::ZERO);
    let sum = |widths: &[Length]| widths.iter().fold(Length::ZERO, |sum, &width| sum + width);
    // The grid is what the last program that laid the table out made of it. One that never did so may have put any numbers
    // there.
    if said.iter().all(|w| *w > Length::ZERO) && sum(&widths).scaled(2, 1) < sum(&said) {
        widths = said;
    } else {
        widths.iter_mut().zip(said).filter(|(w, _)| **w == Length::ZERO).for_each(|(w, said)| *w = said);
    }
    let missing = widths.iter().filter(|w| **w == Length::ZERO).count() as i64;
    let whole = wanted.unwrap_or(column);
    if missing > 0 {
        let share = (whole - sum(&widths)).scaled(1, missing).max(NARROWEST);
        widths.iter_mut().filter(|w| **w == Length::ZERO).for_each(|w| *w = share);
    }
    let have = sum(&widths);
    let grows = wanted.is_some() && have.scaled(2, 1) < whole;
    let mut edges = vec![Length::ZERO];
    let mut at = Length::ZERO;
    for width in widths {
        at = at + width;
        let edge = if grows { at.scaled(whole.smallest(), have.smallest().max(1)) } else { at };
        edges.push(edge.min(FARTHEST));
    }
    edges
}
