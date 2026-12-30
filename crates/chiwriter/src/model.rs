//! What both formats have: paragraphs of columns, with signs in them and above and below them.

use docmeleon_core::{Error, Length, Losses, Unit};
use docmeleon_text::{Page, ParaProps};

use crate::signs::{Face, Set};

/// The font of the numbers that the program works out.
pub(crate) const NUMBERS: u8 = 0;
/// How much of a line a step up or down is.
pub(crate) const STEPS: i16 = 4;

/// How wide a column is: so many parts of an inch.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Pitch {
    pub(crate) parts: u32,
    pub(crate) per_inch: u32,
}

impl Pitch {
    pub(crate) const PICA: Pitch = Pitch { parts: 1, per_inch: 10 };

    /// So many hundredths of a column.
    pub(crate) fn hundredths(self, count: i64) -> Length {
        Length::new(count.saturating_mul(self.parts.into()), Unit::per_inch(self.per_inch * 100))
    }

    pub(crate) fn columns(self, count: usize) -> Length {
        self.hundredths(count as i64 * 100)
    }
}

/// A document of either format.
pub(crate) struct Book {
    pub(crate) fonts: Vec<Option<Face>>,
    pub(crate) set: Set,
    pub(crate) page: Page,
    pub(crate) pitch: Pitch,
    pub(crate) first_page: Option<u32>,
    pub(crate) first_note: Option<u32>,
    pub(crate) author: Option<String>,
    pub(crate) styles: Vec<(String, ParaProps)>,
    pub(crate) main: Vec<Para>,
    pub(crate) bands: Vec<(Band, Vec<Para>)>,
    /// The footnotes that are not in the text, by their marks.
    pub(crate) notes: Vec<(u8, Vec<Para>)>,
    pub(crate) losses: Losses,
}

/// Where a header or footer is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Band {
    pub(crate) is_footer: bool,
    /// `D` for all pages, `E` for the even ones, or the number of a page.
    pub(crate) pages: u8,
}

#[derive(Clone, Debug, Default)]
pub(crate) struct Para {
    pub(crate) place: usize,
    pub(crate) kind: Kind,
    pub(crate) style: Option<usize>,
    pub(crate) props: ParaProps,
    pub(crate) items: Vec<Item>,
    /// The next one is on a new page.
    pub(crate) ends_page: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Kind {
    #[default]
    Text,
    /// Signs that stand where they were put.
    Drawing,
    /// Each line is a row.
    Table,
}

#[derive(Clone, Debug)]
pub(crate) enum Item {
    Column(Column),
    /// Room before a tab stop, so many columns.
    Tab(usize),
    Grid(Box<Grid>),
    Note(Vec<Para>),
    /// The end of a line that the program filled.
    SoftEnd,
    /// The end of a line that has to stay one.
    LineEnd,
    /// What follows is on a new page.
    PageEnd,
}

/// As much of a line as one letter is wide.
#[derive(Clone, Debug, Default)]
pub(crate) struct Column {
    pub(crate) place: usize,
    /// What is on the line.
    pub(crate) sign: Option<Sign>,
    /// What is above and below that, each with how many steps.
    pub(crate) over: Vec<(i16, Sign)>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Sign {
    Key {
        key: u8,
        font: u8,
    },
    /// Put together from others.
    Char(char),
    PageNumber,
    /// The number of a footnote; in a file of the older format, its mark.
    Note(u8),
}

impl Sign {
    pub(crate) fn is_blank(self) -> bool {
        matches!(self, Sign::Key { key: b' ', .. })
    }
}

impl Column {
    /// Whether there is nothing on the line.
    pub(crate) fn is_blank(&self) -> bool {
        self.sign.is_none_or(Sign::is_blank)
    }
}

/// Things in rows and columns: a formula or a table.
#[derive(Clone, Debug, Default)]
pub(crate) struct Grid {
    pub(crate) place: usize,
    pub(crate) name: Vec<u8>,
    pub(crate) rows: usize,
    pub(crate) columns: Vec<GridColumn>,
    /// Row by row.
    pub(crate) cells: Vec<GridCell>,
    pub(crate) bands: Vec<RubberBand>,
}

#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct GridColumn {
    /// How many columns of text it is wide, with the room after it.
    pub(crate) width: u32,
    pub(crate) align: u8,
}

#[derive(Clone, Debug, Default)]
pub(crate) struct GridCell {
    /// There is no room for text in it: a line or a bracket is there.
    pub(crate) is_covered: bool,
    /// How many cells it takes, if it is more than one, and how the text stands in them.
    pub(crate) joined: Option<(usize, u8)>,
    pub(crate) items: Vec<Item>,
}

/// A line or a bracket that is as long as what is beside it.
#[derive(Clone, Debug)]
pub(crate) struct RubberBand {
    pub(crate) name: Vec<u8>,
    pub(crate) is_upright: bool,
    /// The row or the column that it is in.
    pub(crate) at: usize,
    pub(crate) from: usize,
    pub(crate) to: usize,
}

impl Grid {
    pub(crate) fn cell(&self, row: usize, column: usize) -> Option<&GridCell> {
        if column < self.columns.len() { self.cells.get(row * self.columns.len() + column) } else { None }
    }
}

/// Pays for a number of things of one kind.
pub(crate) fn pay<T>(budget: &mut docmeleon_core::Budget, count: usize) -> Result<(), Error> {
    budget.memory(count.saturating_mul(size_of::<T>()))
}
