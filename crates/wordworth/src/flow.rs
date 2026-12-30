//! About where on its page a paragraph is. A file does not say it, but it does say where its boxes are.

use crate::file::{Height, Para};
use crate::pages::Sheet;

/// A place in the text: the page and the column, both counted from 0, and how far down that.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct At {
    pub(crate) page: u32,
    pub(crate) column: u16,
    pub(crate) down: i64,
}

/// Goes down the pages with the text.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Flow {
    at: At,
    /// How high and how wide a column is.
    height: i64,
    width: i64,
    columns: u16,
}

/// The program ends a line with this where the next word has no room.
pub(crate) const LINE_END: u8 = 0x0f;

impl Flow {
    pub(crate) fn new(sheet: &Sheet) -> Flow {
        let (height, width) = sheet.room();
        Flow { at: At::default(), height, width, columns: sheet.columns }
    }

    pub(crate) fn next_page(&mut self) {
        self.at = At { page: self.at.page.saturating_add(1), ..At::default() };
    }

    pub(crate) fn next_column(&mut self) {
        if self.at.column + 1 < self.columns {
            self.at = At { column: self.at.column + 1, down: 0, ..self.at };
        } else {
            self.next_page();
        }
    }

    /// Goes past a paragraph with letters of so many points, and says where it began.
    pub(crate) fn pass(&mut self, para: &Para, size: u16, text: &[u8]) -> At {
        let points = |points: u8| i64::from(points) * 1000;
        let size = i64::from(size);
        let line = match para.height {
            Height::Auto => size * 6 / 5 * 1000,
            Height::Loose => size * 7 / 5 * 1000,
            Height::Points(count) => points(count),
        };
        let lines = match text.iter().filter(|&&byte| byte == LINE_END).count() as i64 {
            // Letters are about half as wide as high.
            0 => 1 + text.len() as i64 * size * 500 / self.width.max(1),
            count => count,
        };
        if self.at.down > 0 {
            self.at.down += points(para.above);
        }
        let mut start = None;
        for _ in 0..lines {
            if self.at.down > 0 && self.at.down + line > self.height {
                self.next_column();
            }
            start.get_or_insert(self.at);
            self.at.down += line;
        }
        self.at.down += points(para.below);
        start.unwrap_or(self.at)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn down_the_pages() {
        let mut sheet = Sheet::default();
        (sheet.height, sheet.top, sheet.bottom, sheet.columns) = (200_000, 50_000, 50_000, 2);
        let mut flow = Flow::new(&sheet);
        let para = Para { above: 6, below: 10, ..Para::default() };
        let at = |page, column, down| At { page, column, down };
        // Two lines of 14 points, and ten points.
        assert_eq!(flow.pass(&para, 12, b"one \x0ftwo\x0f"), at(0, 0, 0));
        // These four end at the bottom of the column.
        assert_eq!(flow.pass(&para, 12, b"a\x0fb\x0fc\x0fd\x0f"), at(0, 0, 44_000));
        assert_eq!(flow.pass(&para, 12, b"\x0f"), at(0, 1, 0));
        flow.next_column();
        assert_eq!(flow.pass(&para, 12, b""), at(1, 0, 0));
        flow.next_page();
        let six = Para { height: Height::Points(12), ..Para::default() };
        assert_eq!(flow.pass(&six, 12, &[b'x'; 200]), at(2, 0, 0));
        // Six lines, for about 36 letters go on one that is 215 points wide.
        assert_eq!(flow.pass(&six, 12, b""), at(2, 0, 72_000));
    }
}
