//! Tables. The files say of each cell where it stands and how large it is; a document has rows of cells from left to right.

use docmeleon_core::{Budget, Error, Length};
use docmeleon_text::{Block, Cell, CellJoin, Paragraph, Row, RowHeight, Sides};

/// A cell and its place: between which lines it is, counted from the left and from the top. The numbers of the lines may be
/// places as well: only their order counts.
#[derive(Clone, Debug)]
pub(crate) struct Placed {
    pub(crate) columns: [u32; 2],
    pub(crate) rows: [u32; 2],
    pub(crate) width: Length,
    pub(crate) height: Length,
    /// The room around its text, if that is not as in the table.
    pub(crate) padding: Option<Sides<Length>>,
    pub(crate) is_heading: bool,
    pub(crate) cell: Cell,
}

/// The rows, and whether all is as the file has it.
pub(crate) struct Made {
    pub(crate) rows: Vec<Row>,
    pub(crate) is_same: bool,
}

/// Paragraphs that are nothing but the place where text could be.
pub(crate) fn nothing() -> Vec<Block> {
    vec![Block::Paragraph(Paragraph::default())]
}

/// Makes rows of cells. No text of a cell gets lost, also if it lies over another one.
pub(crate) fn rows(
    mut cells: Vec<Placed>,
    padding: Sides<Length>,
    budget: &mut Budget,
) -> Result<Made, Error> {
    budget.work(cells.len().saturating_mul(32))?;
    budget.memory(cells.len().saturating_mul(64))?;
    let columns = Lines::new(cells.iter().map(|cell| (cell.columns, cell.width)));
    let lines = Lines::new(cells.iter().map(|cell| (cell.rows, cell.height)));
    let (across, down) = (columns.count(), lines.count());
    let places = across.saturating_mul(down);
    budget.work(places)?;
    budget.memory(places.saturating_mul(4))?;
    let mut is_same = true;
    // Of each place in the grid the cell that is there, counted from 1.
    let mut owners = vec![0u32; places];
    for at in 0..cells.len() {
        let [left, right] = cells[at].columns.map(|line| columns.place(line));
        let [top, bottom] = cells[at].rows.map(|line| lines.place(line));
        budget.work(
            (right.saturating_sub(left)).saturating_mul(bottom.saturating_sub(top)).saturating_add(8),
        )?;
        let spots = || (top..bottom).flat_map(|row| (left..right).map(move |column| row * across + column));
        let taken = spots().find_map(|spot| Some(owners[spot]).filter(|&owner| owner != 0));
        match taken.map(|owner| owner as usize - 1) {
            None if left < right && top < bottom => {
                spots().for_each(|spot| owners[spot] = at as u32 + 1);
            }
            // It has no place of its own: what is in it goes with the one that is there, or the one before it.
            owner => {
                is_same = false;
                let mut blocks = std::mem::take(&mut cells[at].cell.blocks);
                match owner.or(at.checked_sub(1)) {
                    Some(owner) => cells[owner].cell.blocks.append(&mut blocks),
                    None => cells[at].cell.blocks = blocks,
                }
            }
        }
    }
    let mut rows = Vec::new();
    for row in 0..down {
        let owner = |column: usize| owners[row * across + column];
        budget.memory(2 * size_of::<Row>())?;
        let mut made =
            Row { height: RowHeight::AtLeast(lines.between(row, row + 1)), padding, ..Row::default() };
        let mut headings: Option<bool> = None;
        let mut paddings: Option<Option<Sides<Length>>> = None;
        let mut column = 0;
        while column < across {
            let at = owner(column);
            let end = (column..across).find(|&next| owner(next) != at).unwrap_or(across);
            let width = columns.between(column, end);
            column = end;
            budget.memory(2 * size_of::<Cell>() + size_of::<Block>())?;
            let Some(placed) = (at as usize).checked_sub(1).and_then(|at| cells.get_mut(at)) else {
                made.cells.push(Cell { width, blocks: nothing(), ..Cell::default() });
                continue;
            };
            headings = Some(headings.unwrap_or(true) && placed.is_heading);
            is_same &= paddings.is_none_or(|before| before == placed.padding);
            paddings.get_or_insert(placed.padding);
            let [top, bottom] = placed.rows.map(|line| lines.place(line));
            let (join, blocks) = match row == top {
                true if bottom > top + 1 => (CellJoin::First, std::mem::take(&mut placed.cell.blocks)),
                true => (CellJoin::None, std::mem::take(&mut placed.cell.blocks)),
                false => (CellJoin::WithAbove, nothing()),
            };
            let blocks = if blocks.is_empty() { nothing() } else { blocks };
            made.cells.push(Cell { width, join, blocks, ..placed.cell.clone() });
        }
        made.heading = headings == Some(true);
        if let Some(Some(own)) = paddings {
            made.padding = own;
        }
        rows.push(made);
    }
    Ok(Made { rows, is_same })
}

/// The lines of a grid in one direction, by number, and how far each is from the first.
struct Lines(Vec<(u32, Length)>);

impl Lines {
    /// Of cells: between which lines each is, and how large it is.
    fn new(cells: impl Iterator<Item = ([u32; 2], Length)> + Clone) -> Lines {
        let mut numbers: Vec<u32> = cells.clone().flat_map(|(ends, _)| ends).collect();
        numbers.sort_unstable();
        numbers.dedup();
        let mut lines = Lines(numbers.into_iter().map(|number| (number, Length::ZERO)).collect());
        let mut cells: Vec<([u32; 2], Length)> = cells.filter(|(ends, _)| ends[0] < ends[1]).collect();
        cells.sort_by_key(|(ends, _)| ends[1]);
        let mut cells = cells.into_iter().peekable();
        for at in 1..lines.0.len() {
            // A line is where the cells before it end.
            let mut far = lines.0[at - 1].1;
            while let Some((ends, size)) = cells.next_if(|(ends, _)| ends[1] <= lines.0[at].0) {
                far = far.max(lines.0[lines.place(ends[0])].1 + size.max(Length::ZERO));
            }
            lines.0[at].1 = far;
        }
        lines
    }

    /// How many places there are between them.
    fn count(&self) -> usize {
        self.0.len().saturating_sub(1)
    }

    fn place(&self, number: u32) -> usize {
        self.0.partition_point(|line| line.0 < number)
    }

    fn between(&self, from: usize, to: usize) -> Length {
        self.0[to].1 - self.0[from].1
    }
}

#[cfg(test)]
mod tests {
    use docmeleon_core::Limits;
    use docmeleon_text::Inline;

    use super::*;

    fn cell(text: &str, columns: [u32; 2], rows: [u32; 2], width: i64) -> Placed {
        let paragraph = Paragraph { inlines: vec![Inline::text(text)], ..Paragraph::default() };
        Placed {
            columns,
            rows,
            width: Length::points(width),
            height: Length::points(10 * i64::from(rows[1] - rows[0])),
            padding: None,
            is_heading: false,
            cell: Cell { blocks: vec![Block::Paragraph(paragraph)], ..Cell::default() },
        }
    }

    /// Each cell as its text, its width in points and a sign for how it is joined.
    fn show(cells: Vec<Placed>) -> (Vec<String>, bool) {
        let made = rows(cells, Sides::default(), &mut Budget::new(&Limits::default())).unwrap();
        let text = |cell: &Cell| {
            let of = |block: &Block| match block {
                Block::Paragraph(p) => {
                    p.inlines.iter().map(|i| format!("{:?}", i.kind).replace(['"', '(', ')'], "")).collect()
                }
                Block::Table(_) => String::new(),
            };
            let words: Vec<String> = cell.blocks.iter().map(of).collect();
            let join = match cell.join {
                CellJoin::None => "",
                CellJoin::First => "v",
                CellJoin::WithAbove => "^",
            };
            let width = cell.width.in_units(docmeleon_core::Unit::POINT);
            format!("{}{join}{width}", words.join("+").replace("Text", ""))
        };
        let rows = made.rows.iter().map(|row| row.cells.iter().map(text).collect::<Vec<_>>().join(" "));
        (rows.collect(), made.is_same)
    }

    #[test]
    fn joined_cells() {
        let cells = vec![
            cell("a", [0, 1], [0, 2], 30),
            cell("b", [1, 3], [0, 1], 50),
            cell("c", [1, 2], [1, 2], 20),
            cell("d", [2, 3], [1, 2], 30),
        ];
        assert_eq!(show(cells), (vec!["av30 b50".to_owned(), "^30 c20 d30".to_owned()], true));
    }

    #[test]
    fn a_hole_and_a_cell_over_another() {
        let cells = vec![
            cell("a", [0, 100], [0, 1], 10),
            cell("b", [50, 200], [0, 1], 15),
            cell("c", [100, 200], [1, 2], 10),
            cell("d", [3, 3], [1, 2], 0),
        ];
        let (rows, is_same) = show(cells);
        assert_eq!(rows, ["a+b10 10", "10 c+d10"]);
        assert!(!is_same);
        assert_eq!(show(Vec::new()), (Vec::new(), true));
    }

    #[test]
    fn many_cells_cost_what_they_take() {
        let cells = (0..3000).map(|n| cell("", [n, n + 9000], [n, n + 9000], 1)).collect();
        let mut budget = Budget::new(&Limits { memory: 1 << 24, ..Limits::default() });
        assert!(rows(cells, Sides::default(), &mut budget).is_err());
    }
}
