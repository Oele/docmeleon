//! The header and the footer, of which Write has one each for all pages, and the paper.

use super::*;

impl<'a> Writer<'a> {
    pub(super) fn paper(&mut self, number: Option<u32>) -> Paper {
        let Page { width, height, margins, gutter, header, footer } = self.page;
        let twips = |at: Length| at.in_units(Unit::TWIP).clamp(0, 31_680) as u16;
        let first_page = number.and_then(|n| u16::try_from(n).ok()).filter(|&n| n != u16::MAX);
        if number.is_some() && first_page.is_none() {
            self.lose_all(What::Section, How::Dropped);
        }
        Paper {
            height: twips(height),
            width: twips(width),
            first_page,
            top: twips(margins.top),
            text_height: twips(height - margins.top - margins.bottom),
            left: twips(margins.left + gutter),
            text_width: twips(width - margins.left - margins.right - gutter),
            header: twips(header),
            footer: twips(height - footer),
        }
    }

    /// Writes the header or the footer. Its paragraphs come before the text.
    pub(super) fn band_paragraphs(&mut self, first: &'a Section, is_footer: bool) -> Result<(), Error> {
        let bands = |section: &'a Section| if is_footer { &section.footers } else { &section.headers };
        let Some(band) = self.band(bands) else { return Ok(()) };
        // Each paragraph can be on the first page or not: enough for one that has some of the others.
        let mut on_first = vec![!first.first_page_differs; band.len()];
        if let Some(own) = bands(first).first.as_ref().filter(|_| first.first_page_differs) {
            let mut left = &own[..];
            for (block, is_on) in band.iter().zip(&mut on_first) {
                *is_on = left.first() == Some(block);
                left = &left[usize::from(*is_on)..];
            }
            if !left.is_empty() && says_something(own) {
                self.lose_all(What::Header, How::Dropped);
                on_first.fill(false);
            }
        }
        for (block, on_first_page) in band.iter().zip(on_first) {
            self.band = Some(Band { is_footer, on_first_page });
            self.blocks(std::slice::from_ref(block))?;
        }
        self.band = None;
        Ok(())
    }

    fn band(&mut self, bands: impl Fn(&'a Section) -> &'a Bands) -> Option<&'a [Block]> {
        let document = self.document;
        let of = |section: &'a Section| {
            let Bands { other, even, .. } = bands(section);
            let even = even.as_ref().filter(|_| document.even_pages_differ);
            [other.as_ref(), even]
        };
        // One that says something comes before an empty one, which only takes room.
        let all = || document.sections.iter().flat_map(of).flatten().filter(|blocks| !blocks.is_empty());
        let full = || all().filter(|blocks| says_something(blocks));
        let band = full().next().or_else(|| all().next());
        let other_firsts = document.sections.iter().enumerate().filter(|(number, section)| {
            let own = bands(section).first.as_ref().filter(|_| section.first_page_differs);
            (*number > 0 || band.is_none()) && own.is_some_and(|own| says_something(own))
        });
        let others = full().filter(|other| Some(&other[..]) != band.map(|band| &band[..])).count();
        for _ in 0..others + other_firsts.count() {
            self.lose_all(What::Header, How::Dropped);
        }
        band.map(|band| &band[..])
    }
}

/// Whether a header has more in it than empty paragraphs.
fn says_something(blocks: &[Block]) -> bool {
    blocks.iter().any(|block| match block {
        Block::Paragraph(p) => !p.is_empty(),
        Block::Table(_) => true,
    })
}
