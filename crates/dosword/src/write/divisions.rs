//! Sections, and their headers and footers.

use docmeleon_text::Bands;

use super::*;

/// The headers and the footers for odd, for even and for first pages.
pub(super) type State<'a> = [[&'a [Block]; 3]; 2];

impl<'a> Writer<'a> {
    pub(super) fn section(&mut self, number: usize) -> Result<(), Error> {
        let sections = &self.document.sections;
        let section = &sections[number];
        self.page = section.page;
        self.ends_named = None;
        let goes_on = matches!(section.start, SectionStart::Continuous | SectionStart::Column);
        self.at_top = number == 0 || !goes_on;
        self.headers(section, false)?;
        self.headers(section, true)?;
        self.blocks(&section.blocks)?;
        if section.blocks.is_empty() {
            self.end(&Ruler::default(), Look::default())?;
        }
        // Text after the last mark is in a division of the usual kind.
        let division = self.division(section, number == 0);
        if number + 1 < sections.len() || division != Division::default() {
            self.add(&[byte::PAGE_BREAK], Look::default())?;
            self.budget.memory(2 * (size_of::<Division>() + size_of::<(usize, Ruler)>()))?;
            self.out.rulers.push((self.out.text.len(), Ruler::default()));
            self.out.divisions.push((self.out.text.len(), division));
        }
        Ok(())
    }

    /// Writes the headers or the footers of a section that are others than those before it. They come before its text.
    fn headers(&mut self, section: &'a Section, is_footer: bool) -> Result<(), Error> {
        let Bands { other, even, first } = if is_footer { &section.footers } else { &section.headers };
        let known = &mut self.bands[usize::from(is_footer)];
        for (known, said) in known.iter_mut().zip([other, even, first]) {
            if let Some(blocks) = said {
                *known = blocks;
            }
        }
        let [other, even, first] = *known;
        let is = |is: bool, blocks| if is { blocks } else { other };
        let wanted =
            [other, is(self.document.even_pages_differ, even), is(section.first_page_differs, first)];
        let before = std::mem::replace(&mut self.written_bands[usize::from(is_footer)], wanted);
        if before.iter().zip(wanted).all(|(before, wanted)| is_same(before, wanted)) {
            return Ok(());
        }
        let mut is_done = [false; 3];
        for slot in 0..3 {
            let on = wanted.map(|blocks| is_same(blocks, wanted[slot]));
            let was_empty = before.iter().zip(on).all(|(before, on)| !on || before.is_empty());
            if is_done[slot] || wanted[slot].is_empty() && was_empty {
                continue;
            }
            is_done = [0, 1, 2].map(|at| is_done[at] || on[at]);
            let [on_odd, on_even, on_first] = on;
            self.band = Some(Band { is_footer, on_odd, on_even, on_first });
            self.blocks(wanted[slot])?;
            if wanted[slot].is_empty() {
                self.end(&Ruler { from_margin: true, ..Ruler::default() }, Look::default())?;
            }
        }
        self.band = None;
        Ok(())
    }

    fn division(&mut self, section: &Section, is_first: bool) -> Division {
        let usual = Division::default();
        let Page { width, height, margins, gutter, header, footer } = section.page;
        let twips = |at: Length| at.in_units(Unit::TWIP).clamp(0, 0x7fff) as u16;
        let columns = section.columns.count.clamp(1, 100);
        let gap = if columns > 1 { twips(section.columns.gap) } else { usual.gap };
        let text = width - margins.left - margins.right - gutter;
        let text = text - Length::twips(i64::from(gap) * i64::from(columns - 1));
        let numbers = match section.page_numbers {
            NumberKind::Decimal => Some(0),
            NumberKind::UpperRoman => Some(1),
            NumberKind::LowerRoman => Some(2),
            NumberKind::UpperLetter => Some(3),
            NumberKind::LowerLetter => Some(4),
            _ => None,
        };
        let first_page = section.first_page.and_then(|n| u16::try_from(n).ok());
        let first_page = first_page.filter(|&n| n > 0 && n != u16::MAX);
        let division = Division {
            is_styled: false,
            start: match section.start {
                SectionStart::Page => 2,
                SectionStart::OddPage => 3,
                SectionStart::EvenPage => 4,
                _ if is_first => 2,
                SectionStart::Column => 1,
                _ => 0,
            },
            numbers: numbers.unwrap_or(0),
            height: twips(height),
            width: twips(width),
            first_page,
            top: twips(margins.top),
            text_height: twips(height - margins.top - margins.bottom),
            left: twips(margins.left),
            text_width: twips(text) / columns,
            mirrored: self.document.mirrored_margins,
            notes_at_end: self.ends_named == Some(NoteKind::Endnote),
            columns: columns as u8,
            header: twips(header),
            footer: twips(height - footer),
            gap,
            gutter: twips(gutter),
            ..usual
        };
        let losses = [
            (section.columns.line && columns > 1, How::Dropped),
            (numbers.is_none(), How::Approximated),
            (section.columns.count > columns, How::Approximated),
            (section.first_page.is_some() && first_page.is_none(), How::Dropped),
            (!division.is_sound(), How::Replaced),
        ];
        for (_, how) in losses.into_iter().filter(|loss| loss.0) {
            self.lose(What::Section, how);
        }
        let division = if division.is_sound() {
            division
        } else {
            Division {
                start: division.start,
                numbers: division.numbers,
                first_page,
                notes_at_end: division.notes_at_end,
                mirrored: division.mirrored,
                is_styled: false,
                ..usual
            }
        };
        // One in which nothing else is said is of the usual kind.
        if (Division { is_styled: usual.is_styled, ..division }) == usual { usual } else { division }
    }
}

/// Whether two headers are the same.
fn is_same(a: &[Block], b: &[Block]) -> bool {
    std::ptr::eq(a, b) || a == b
}
