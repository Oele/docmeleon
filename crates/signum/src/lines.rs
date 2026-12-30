//! Lines of letters, each with where it stands.

use docmeleon_core::{Budget, Error};

use crate::widths::BLANK;

/// Whether a letter stands on its line.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Height {
    #[default]
    On,
    Above,
    Below,
}

/// A letter on the page. Widths are in 1/90 inch.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Cell {
    /// Where it begins, from the left edge.
    pub x: i32,
    /// Where the next letter of its word would begin.
    pub end: i32,
    pub letter: char,
    pub font: u8,
    /// Its bits in the file.
    pub look: u8,
    pub height: Height,
    pub is_underlined: bool,
}

impl Cell {
    /// The bit of a letter that is wide.
    pub(crate) const WIDE: u8 = 0x10;

    /// The room between it and the next letter. Behind a wide letter blanks are wide too.
    pub(crate) fn room(&self, next: &Cell) -> i32 {
        let room = next.x.saturating_sub(self.end);
        if self.look & Cell::WIDE == 0 { room } else { room / 2 }
    }
}

/// A line with something on it.
#[derive(Clone, Debug, Default)]
pub(crate) struct TextLine {
    /// How low it is on the page, in 1/54 inch.
    pub y: i32,
    /// It is a line of the text, and not between two.
    pub is_main: bool,
    /// A paragraph begins with it.
    pub is_first: bool,
    pub cells: Vec<Cell>,
}

impl TextLine {
    pub(crate) fn start(&self) -> i32 {
        self.cells.first().map_or(0, |cell| cell.x)
    }

    pub(crate) fn end(&self) -> i32 {
        self.cells.last().map_or(0, |cell| cell.end)
    }

    /// The parts of a line with at least so much room between them.
    pub(crate) fn parts(&self, room: i32) -> impl Iterator<Item = &[Cell]> {
        self.cells.chunk_by(move |one, next| one.room(next) < room)
    }
}

/// The dash of the fonts, which stands so high that a line of them one line lower is a line under the text.
const DASH: char = '–';

/// Puts what stands a little above or below a line of the text into that line: letters where it has room for them, and dashes as a line
/// under its letters. What does not fit stays a line of its own. `pitch` is how far lines are
/// apart.
pub(crate) fn join_between(
    lines: Vec<TextLine>,
    pitch: i32,
    budget: &mut Budget,
) -> Result<Vec<TextLine>, Error> {
    let mut all: Vec<TextLine> = Vec::with_capacity(lines.len());
    let mut lines = lines.into_iter().peekable();
    // The lines between two lines of the text, for which the next one has to be known.
    let mut between: Vec<TextLine> = Vec::new();
    loop {
        let next = lines.next();
        if let Some(line) = &next
            && !line.is_main
        {
            between.extend(next);
            continue;
        }
        let mut above = all.pop_if(|line| line.is_main);
        let mut below = next;
        let is_over = below.is_none();
        let mut rest = Vec::new();
        for mut line in between.drain(..) {
            // The nearest line first.
            let to = |other: &Option<TextLine>| {
                other.as_ref().map_or(i32::MAX, |other| other.y.saturating_sub(line.y).saturating_abs())
            };
            let near = [(to(&above), Height::Below), (to(&below), Height::Above)];
            let order = if near[1].0 < near[0].0 { [near[1], near[0]] } else { near };
            for (far, height) in order {
                let other = if height == Height::Below { &mut above } else { &mut below };
                if let Some(other) = other
                    && far <= pitch * 3 / 4
                {
                    budget.work(line.cells.len() + other.cells.len())?;
                    let height = if far <= 1 { Height::On } else { height };
                    put(&mut line, other, height);
                }
            }
            if !line.cells.is_empty() {
                rest.push(line);
            }
        }
        all.extend(above);
        all.extend(rest);
        all.extend(below);
        if is_over {
            return Ok(all);
        }
    }
}

/// Moves the words of a line into another one, as far as there is room for them.
fn put(line: &mut TextLine, other: &mut TextLine, height: Height) {
    /// Two letters may be so near to each other.
    const OVERLAP: i32 = 2;
    /// Farther beside a line they are not a part of it.
    const NEAR: i32 = 10;
    let mut added = Vec::new();
    let mut rest = Vec::new();
    for part in line.parts(BLANK) {
        let [start, end] = [part.first().map_or(0, |cell| cell.x), part.last().map_or(0, |cell| cell.end)];
        let after = other.cells.partition_point(|cell| cell.x < start);
        let has_room = other.cells.get(after).is_none_or(|next| end <= next.x + OVERLAP)
            && after.checked_sub(1).is_none_or(|last| other.cells[last].end <= start + OVERLAP);
        let is_beside = if after == 0 {
            other.start() - end <= NEAR
        } else {
            after < other.cells.len() || start - other.end() <= NEAR
        };
        let is_dash = height == Height::Below && part.iter().all(|cell| cell.letter == DASH);
        if has_room && is_beside {
            // A low dash is the line that some put between two words.
            let set = |cell: &Cell| match is_dash {
                true => Cell { letter: '_', ..*cell },
                false => Cell { height, ..*cell },
            };
            added.extend(part.iter().map(set));
            continue;
        }
        let middle = |cell: &Cell| (cell.x + cell.end) / 2;
        let from = other.cells.partition_point(|cell| middle(cell) < start);
        let to = other.cells.partition_point(|cell| middle(cell) < end);
        if is_dash && from < to {
            other.cells[from..to].iter_mut().for_each(|cell| cell.is_underlined = true);
        } else {
            rest.extend_from_slice(part);
        }
    }
    line.cells = rest;
    if !added.is_empty() {
        other.cells.extend(added);
        other.cells.sort_by_key(|cell| cell.x);
    }
}
