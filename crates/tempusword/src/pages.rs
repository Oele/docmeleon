//! Paper, margins and columns.

use docmeleon_core::Length;
use docmeleon_text::{Column, Columns, Page, Sides};

use crate::file::{Half, Layout, Rect};

/// Paper that a layout can be for, in points.
const PAPER: std::ops::RangeInclusive<u16> = 72..=4000;
/// The least width and height of a column.
const LEAST: u16 = 18;
/// So much of a header may stand where the text is: its place is mostly higher than what is in it.
const OVERLAP: u16 = 36;
/// A4, and about the margins that the program gives by itself, for files that do not say it.
const USUAL: Layout = {
    let text = Rect { left: 84, top: 84, right: 511, bottom: 758 };
    let none = Rect { left: 0, top: 0, right: 0, bottom: 0 };
    let half = Half {
        header: none,
        columns: [text, none, none, none, none, none, none, none, none],
        footer: none,
        count: 1,
    };
    Layout { halves: [half, half], width: 595, height: 842 }
};

/// What a layout comes to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Sheet {
    pub page: Page,
    pub columns: Columns,
    /// How much more is free at the left and at the right of the header than of the text, and the same for the footer, in dots.
    pub shifts: [[i32; 2]; 2],
    /// Whether the header, and the footer, stands beside the text and not above or below it.
    pub is_beside: [bool; 2],
    /// Whether much of the header, and of the footer, has text beside it, which will have to make way for it.
    pub is_over: [bool; 2],
    /// Whether the margins of pages with an even number are those of the others, but at the other side.
    pub is_mirrored: bool,
    /// Whether it is all that the layout says.
    pub is_exact: bool,
}

impl Sheet {
    pub(crate) fn of(layout: Option<&Layout>) -> Sheet {
        let layout = layout.filter(|layout| is_likely(layout));
        let Layout { halves: [even, odd], width, height } = layout.unwrap_or(&USUAL);
        let sides = |half: &Half| {
            let columns = columns(half);
            let left = columns.iter().map(|column| column.left).min().unwrap_or(0);
            let right = columns.iter().map(|column| column.right).max().unwrap_or(0);
            [left, width - right]
        };
        let points = |n: u16| Length::points(n.into());
        let [left, right] = sides(odd);
        let text = columns(odd);
        let top = text.iter().map(|column| column.top).min().unwrap_or(0);
        let bottom = height - text.iter().map(|column| column.bottom).max().unwrap_or(0);
        let shift = |band: &Rect| {
            let is_there = band.left < band.right && band.right <= *width;
            let more = |from: u16, to: u16| (i32::from(to) - i32::from(from)) * 5 / 4;
            if is_there { [more(left, band.left), more(right, width - band.right)] } else { [0; 2] }
        };
        let bands = [&odd.header, &odd.footer];
        let is_beside = bands.map(|band| band.left >= width - right || (1..=left).contains(&band.right));
        let gap = |n: usize| text.get(n + 1).map_or(0, |next| next.left.saturating_sub(text[n].right));
        let column = |n: usize| Column { width: points(text[n].right - text[n].left), gap: points(gap(n)) };
        let uneven: Vec<Column> = (0..text.len()).map(column).collect();
        let is_even = uneven.windows(2).all(|two| two[0].width == two[1].width)
            && uneven.windows(3).all(|three| three[0].gap == three[1].gap);
        let is_mirrored = sides(even) == [right, left] && left != right;
        // The other pages may have another height of text, or other columns.
        let is_same = columns(even).iter().map(|column| (column.top, column.bottom)).collect::<Vec<_>>()
            == text.iter().map(|column| (column.top, column.bottom)).collect::<Vec<_>>();
        Sheet {
            page: Page {
                width: points(*width),
                height: points(*height),
                margins: Sides {
                    top: points(top),
                    bottom: points(bottom),
                    left: points(left),
                    right: points(right),
                },
                header: points(if odd.header.bottom > 0 { odd.header.top.min(top) } else { top / 2 }),
                footer: points(match odd.footer.bottom {
                    0 => bottom / 2,
                    end => height.saturating_sub(end).min(bottom),
                }),
                ..Page::default()
            },
            columns: Columns {
                count: text.len() as u16,
                gap: points(gap(0)),
                uneven: if is_even { Vec::new() } else { uneven },
                ..Columns::default()
            },
            shifts: bands.map(shift),
            is_beside,
            is_over: [
                odd.header.bottom > top.saturating_add(OVERLAP),
                odd.footer.bottom > 0 && odd.footer.top.saturating_add(OVERLAP) < height - bottom,
            ],
            is_mirrored,
            is_exact: layout.is_some() && is_same && (is_mirrored || sides(even) == [left, right]),
        }
    }
}

/// The columns of a page.
fn columns(half: &Half) -> &[Rect] {
    &half.columns[..usize::from(half.count).clamp(1, half.columns.len())]
}

/// Whether text can stand on such pages.
fn is_likely(layout: &Layout) -> bool {
    let fits = |half: &Half| {
        let columns = columns(half);
        columns.windows(2).all(|two| two[0].right <= two[1].left)
            && columns.iter().all(|column| {
                column.right.saturating_sub(column.left) >= LEAST
                    && column.bottom.saturating_sub(column.top) >= LEAST
                    && column.right <= layout.width
                    && column.bottom <= layout.height
            })
    };
    PAPER.contains(&layout.width) && PAPER.contains(&layout.height) && layout.halves.iter().all(fits)
}
