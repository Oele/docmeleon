//! The header and the footer, of which MacWrite has one each for all pages, and the paper.

use super::*;

impl<'a> Writer<'a> {
    pub(super) fn band(&mut self, bands: impl Fn(&'a Section) -> &'a Bands) -> Option<&'a [Block]> {
        let document = self.document;
        let of = |section: &'a Section| {
            let Bands { other, first, even } = bands(section);
            let first = first.as_ref().filter(|_| section.first_page_differs);
            let even = even.as_ref().filter(|_| document.even_pages_differ);
            [other.as_ref(), even, first]
        };
        // That of most pages comes first, and one that says something before an empty one, which only takes room.
        let all = || document.sections.iter().flat_map(of).flatten().filter(|blocks| !blocks.is_empty());
        let full = || all().filter(|blocks| says_something(blocks));
        let band = full().next().or_else(|| all().next())?;
        for _ in full().filter(|other| *other != band) {
            self.lose_all(What::Header, How::Dropped);
        }
        Some(band)
    }

    /// Whether the first page goes without its header and footer.
    pub(super) fn title_page(&mut self, first: &Section, bands: [Option<&[Block]>; 2]) -> bool {
        let is_empty = |bands: &Bands| bands.first.as_ref().is_none_or(|blocks| !says_something(blocks));
        let has_any = bands.iter().any(Option::is_some);
        if !first.first_page_differs || !has_any {
            return false;
        }
        let are_empty = [&first.headers, &first.footers].map(is_empty);
        let is_title = are_empty == [true; 2];
        if !is_title && are_empty != [false; 2] {
            self.lose_all(What::Header, How::Approximated);
        }
        is_title
    }

    /// The print record: the document's own, if it still says what the page is.
    pub(super) fn record(&mut self, section: &Section, has: [bool; 2]) -> Vec<u8> {
        let page = &section.page;
        // Where the printer starts and ends, for MacWrite puts the header and the text there.
        let edges = [
            if has[0] { page.header } else { page.margins.top },
            if has[1] { page.footer } else { page.margins.bottom },
        ];
        let own = section.own.iter().find(|own| own.format == crate::NAME && own.key == RECORD);
        if let Some(own) = own.filter(|own| own.data.len() == 120)
            && let Some(paper) = Paper::of(&own.data)
        {
            let Page { width, height, header, footer, .. } = paper.page;
            if (width, height, [header, footer]) == (page.width, page.height, edges) {
                self.across = paper.across;
                return own.data.to_vec();
            }
        }
        print_record::new(page.width, page.height, edges)
    }

    /// Writes a header or a footer, or for one that is not there an empty one. Gives its height too.
    pub(super) fn band_window(
        &mut self,
        blocks: Option<&'a [Block]>,
        is_header: bool,
    ) -> Result<BandWindow, Error> {
        self.start(0, i32::MAX);
        self.in_band = true;
        let mut fill = 0;
        if let Some(blocks) = blocks {
            let page = &self.page;
            let room =
                if is_header { page.margins.top - page.header } else { page.margins.bottom - page.footer };
            if !is_header {
                // What it needs is known after it was written once.
                let was = (self.losses.clone(), self.paragraph);
                let notes = (self.written_notes.clone(), self.note_counts);
                self.blocks(blocks)?;
                (self.losses, self.paragraph) = was;
                (self.written_notes, self.note_counts) = notes;
                self.end_notes.clear();
                fill = lines_in(room, self.out.top);
                self.start(0, i32::MAX);
                self.fill(fill);
            }
            self.blocks(blocks)?;
            if is_header {
                fill = lines_in(room, self.out.top);
                self.fill(fill);
            }
        }
        if fill > 0 {
            self.lose_all(What::Header, How::Approximated);
        }
        self.in_band = false;
        let height = self.out.top;
        Ok((self.finish(), height))
    }

    /// Adds empty lines of a sixth of an inch, to have the room there that the page says.
    pub(super) fn fill(&mut self, lines: i32) {
        let ruler = Ruler { six_lines: true, ..self.ruler_of(&ParaProps::default(), 0) };
        for _ in 0..lines {
            self.line(Line::default(), Some(first_look()), &ruler);
        }
    }
}

/// A band's window, and how high it is.
type BandWindow = (Window<'static>, i32);

/// Whether a header has more in it than empty paragraphs.
fn says_something(blocks: &[Block]) -> bool {
    blocks.iter().any(|block| match block {
        Block::Paragraph(p) => !p.inlines.is_empty(),
        Block::Table(_) => true,
    })
}

/// How many lines of a sixth of an inch fill the room that a header or a footer leaves.
fn lines_in(room: Length, height: i32) -> i32 {
    let left = room.in_units(Unit::POINT).clamp(0, 2000) as i32 - height;
    (left.max(0) + 6) / 12
}
