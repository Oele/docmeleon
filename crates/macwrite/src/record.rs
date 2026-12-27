//! The Print Manager's print record: the paper, and how much of it the printer reaches. MacWrite has no margins at the top and
//! the bottom of its own: the header and the text begin where the printer does.

use docmeleon_core::{Length, Unit};
use docmeleon_packing::print_record;
use docmeleon_text::{Page, Sides};

/// What a print record says.
pub(crate) struct Paper {
    /// The printer's dots in an inch, across.
    pub across: Unit,
    /// The paper. Its margins at the left and the right are an inch: those are a matter of rulers.
    pub page: Page,
    /// Whether it was to be printed smaller or larger. The page is then as large as the text takes it to be.
    pub is_scaled: bool,
}

/// Where a ruler's places count from: an inch from the paper's left edge.
pub(crate) const ORIGIN: Length = Length::points(72);

impl Paper {
    /// Letter, for a record that says nothing.
    pub(crate) fn unknown() -> Paper {
        Paper { across: Unit::POINT, page: page(612, 792, [36, 36], [Unit::POINT; 2]), is_scaled: false }
    }

    pub(crate) fn of(record: &[u8]) -> Option<Paper> {
        let word = |at: usize| Some(i64::from(i16::from_be_bytes([*record.get(at)?, *record.get(at + 1)?])));
        // Some records say nothing of the dots down, and yet of the paper.
        let dots = |at: usize| Some(word(at)?).filter(|n| (36..=1200).contains(n)).or(Some(72));
        let (down, across) = (dots(4)?, dots(6)?);
        let (page_top, page_bottom) = (word(8)?, word(12)?);
        let [top, left, bottom, right] = [word(16)?, word(18)?, word(20)?, word(22)?];
        let (width, height) = (right - left, bottom - top);
        // From an inch to seventy.
        let is_paper = |n: i64, dots: i64| (dots..=70 * dots).contains(&n);
        if !is_paper(width, across) || !is_paper(height, down) {
            return None;
        }
        let edge = |n: i64| if (0..=height / 3).contains(&n) { n } else { down / 2 };
        let units = [down, across].map(|dots| Unit::per_inch(dots as u32));
        let edges = [edge(page_top - top), edge(bottom - page_bottom)];
        Some(Paper {
            across: units[1],
            page: page(width, height, edges, units),
            is_scaled: print_record::scale(record) != 100,
        })
    }
}

fn page(width: i64, height: i64, [top, bottom]: [i64; 2], [down, across]: [Unit; 2]) -> Page {
    let (header, footer) = (Length::new(top, down), Length::new(bottom, down));
    Page {
        width: Length::new(width, across),
        height: Length::new(height, down),
        margins: Sides { top: header, right: ORIGIN, bottom: footer, left: ORIGIN },
        gutter: Length::ZERO,
        header,
        footer,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_record_says_what_it_was_made_of() {
        let [width, height, top, bottom] = [595, 842, 72, 50].map(Length::points);
        let made = print_record::new(width, height, [top, bottom]);
        let paper = Paper::of(&made).unwrap();
        assert_eq!((made.len(), paper.is_scaled, paper.across), (120, false, Unit::POINT));
        let Page { margins, header, footer, .. } = paper.page;
        assert_eq!((paper.page.width, paper.page.height), (width, height));
        assert_eq!([margins.top, header, margins.bottom, footer], [top, top, bottom, bottom]);
    }

    #[test]
    fn an_empty_record_says_nothing() {
        assert!(Paper::of(&[0; 120]).is_none());
        assert!(Paper::of(&[]).is_none());
    }
}
