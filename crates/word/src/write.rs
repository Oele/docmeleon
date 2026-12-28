//! From a document to a file: what both formats have to work out before they can say it.

pub mod lists;
pub mod paras;
pub mod pictures;
pub mod styles;
pub mod tables;
pub mod text;

use docmeleon_text::Columns;

/// The most columns that text can have.
const MOST_COLUMNS: usize = 45;

/// How many columns a section has in the file, and whether that is all of them.
pub fn columns_of(columns: &Columns) -> (usize, bool) {
    let all = if columns.uneven.len() > 1 { columns.uneven.len() } else { usize::from(columns.count.max(1)) };
    (all.min(MOST_COLUMNS), all <= MOST_COLUMNS)
}
