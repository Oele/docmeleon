//! The tables of a frame: which letters are in them, and how they stand.

use docmeleon_core::Length;

use crate::file::{Part, long, signed, word};
use crate::style::length;

/// More columns than this a table does not have.
const MOST_COLUMNS: usize = 200;
/// The edges of a cell that have a line.
pub(crate) const LEFT: u16 = 1;
pub(crate) const RIGHT: u16 = 2;
pub(crate) const TOP: u16 = 4;
pub(crate) const BOTTOM: u16 = 8;

/// Where the things are in the record of a table, of which there are two kinds.
struct Places {
    record: u16,
    spans: u16,
    cells: u16,
    rows: usize,
    line: usize,
    room: [usize; 2],
    height: Option<usize>,
    left: Option<usize>,
    edges: usize,
}

const KINDS: [Places; 2] = [
    Places {
        record: 14,
        spans: 15,
        cells: 16,
        rows: 0,
        line: 8,
        room: [12, 16],
        height: Some(4),
        left: Some(26),
        edges: 30,
    },
    Places {
        record: 19,
        spans: 20,
        cells: 21,
        rows: 18,
        line: 26,
        room: [30, 34],
        height: None,
        left: None,
        edges: 60,
    },
];

/// A table.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Table {
    /// The first letter in it, and how many there are.
    pub from: usize,
    pub len: usize,
    /// How wide each of its columns is.
    pub columns: Vec<Length>,
    pub left: Length,
    /// How high a row is at least.
    pub height: Length,
    /// The lines, and the room between the edges of cells and their text: beside it, and above and below.
    pub line: Length,
    pub room: [Length; 2],
    /// Its cells, row by row: how many letters each has, and which edges have a line.
    pub cells: Vec<(usize, u16)>,
}

/// The tables of a frame, in the order of its text.
pub(crate) fn tables(parts: &[Part<'_>]) -> Vec<Table> {
    let part = |kind: u16| parts.iter().find(|part| part.kind == kind);
    let mut tables = Vec::new();
    for places in KINDS {
        let (Some(record), Some(spans), Some(cells)) =
            (part(places.record), part(places.spans), part(places.cells))
        else {
            continue;
        };
        let mut records = record.data;
        let mut cells =
            cells.data.as_chunks::<6>().0.iter().map(|cell| (long(cell, 0) as usize, word(cell, 4)));
        let mut from = 0usize;
        for span in spans.data.as_chunks::<8>().0 {
            let [len, count] = [0, 4].map(|at| long(span, at) as usize);
            if count > 0 && !records.is_empty() {
                // The newer kind is as long as it has columns, with two numbers for each.
                let size =
                    if record.each > 0 { record.each } else { places.edges + 8 * places.columns(records) };
                let (table, rest) = records.split_at(size.min(records.len()));
                records = rest;
                tables.push(places.table(table, from, len, cells.by_ref().take(count).collect()));
            }
            from = from.saturating_add(len);
        }
    }
    tables.sort_by_key(|table| table.from);
    tables
}

impl Places {
    fn columns(&self, record: &[u8]) -> usize {
        usize::from(word(record, self.rows + 2)).clamp(1, MOST_COLUMNS)
    }

    fn table(&self, record: &[u8], from: usize, len: usize, cells: Vec<(usize, u16)>) -> Table {
        let at = |place: usize| length(signed(record, place)).unwrap_or(Length::ZERO).max(Length::ZERO);
        let left = self.left.map_or(Length::ZERO, at);
        // The right edges of the columns, which are farther in the frame each time.
        let mut before = left;
        let edges = (0..self.columns(record)).map(|n| at(self.edges + 4 * n));
        let columns = edges.map(|edge| {
            let width = edge - before;
            before = before.max(edge);
            width.max(Length::points(1))
        });
        let line = at(self.line);
        Table {
            from,
            len,
            columns: columns.collect(),
            left,
            height: self.height.map_or(Length::ZERO, at),
            line,
            room: self.room.map(|place| at(place) + line).map(|both| both.scaled(1, 2)),
            cells,
        }
    }
}
