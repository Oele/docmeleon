//! Divisions, and the headers and footers that hold in them.

use docmeleon_text::{
    Bands, Block, Columns, Field, FieldKind, InlineKind, NumberKind, Section, SectionStart,
};

use super::*;

/// On which pages: odd ones, even ones, and the first one of a division.
const ODD: usize = 0;
const EVEN: usize = 1;
const FIRST: usize = 2;

/// A header or a footer: which of all that there are, 0 for none, and how far from the margin Word puts its own number of the page, and whether that is above it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Running {
    group: usize,
    number: Option<(Length, bool)>,
}

/// The headers and the footers that hold somewhere.
type State = [[Running; 3]; 2];

struct Divider {
    /// All headers and footers, each with its paragraphs.
    groups: Vec<Vec<Block>>,
    /// What holds where the reader is, and at the start of the section.
    now: State,
    start: State,
    /// What the sections before have.
    known: State,
    even_pages_differ: bool,
}

impl<'a> Reader<'a> {
    /// Reads the text up to here.
    pub(super) fn divisions(&mut self, body: usize) -> Result<(), Error> {
        let mut divider = Divider {
            groups: vec![Vec::new()],
            now: State::default(),
            start: State::default(),
            known: State::default(),
            even_pages_differ: false,
        };
        let mut start = 0;
        let ends = self.parts.divisions.iter().map(|&(end, division)| (end.min(body), division));
        for (number, (end, division)) in ends.chain([(body, self.parts.system.division())]).enumerate() {
            // After the last mark there need not be anything.
            if number > 0 && start == body {
                break;
            }
            self.division(number, &division, start..end, &mut divider)?;
            start = end;
        }
        self.document.even_pages_differ = divider.even_pages_differ;
        if !divider.even_pages_differ {
            for section in &mut self.document.sections {
                (section.headers.even, section.footers.even) = (None, None);
            }
        }
        Ok(())
    }

    fn division(
        &mut self,
        number: usize,
        division: &Division,
        range: std::ops::Range<usize>,
        divider: &mut Divider,
    ) -> Result<(), Error> {
        let usual = self.parts.system.division();
        if division.is_styled && division.style != usual.style {
            self.lose(What::Section, How::Approximated);
        }
        let is_sound = division.is_sound();
        if !is_sound {
            self.lose(What::Section, How::Replaced);
        }
        let division = if division.is_styled || !is_sound { &usual } else { division };
        self.page = self.paper(division);
        let mut first = self.section(division, number == 0);
        first.first_page = division.first_page.filter(|&page| page > 0).map(u32::from);
        self.document.mirrored_margins |= division.mirrored;
        if division.has_line_numbers {
            self.lose(What::Section, How::Dropped);
        }
        for state in &mut divider.now {
            for running in state {
                running.number = None;
            }
        }
        let is_low = u32::from(division.number_top) * 2 > u32::from(division.height);
        if division.has_page_numbers {
            let left = Length::twips(division.number_left.into()) - self.page.margins.left;
            let is_before = division.number_top <= if is_low { division.footer } else { division.header };
            for running in &mut divider.now[usize::from(is_low)] {
                running.number = Some((left, is_before));
            }
        }

        let mut section = first;
        let mut is_first = true;
        // Those below each other are for the same pages, or for some of them each.
        let mut bunch = Vec::new();
        let starts_even = division.first_page.is_some_and(|page| page.is_multiple_of(2));
        for placed in self.paragraphs(range)? {
            let block = Block::Paragraph(placed.paragraph);
            if let Some(band) = placed.band {
                bunch.push((band, block));
                continue;
            }
            self.hold(&mut bunch, starts_even, divider)?;
            if section.blocks.is_empty() {
                divider.start = divider.now;
            } else if divider.start != divider.now {
                // They hold from the next page on, as those of a section that starts in the middle of a page do.
                self.finish(section, division, is_first, divider)?;
                section = self.section(&Division { start: 0, ..*division }, false);
                is_first = false;
                divider.start = divider.now;
            }
            section.blocks.push(block);
        }
        self.hold(&mut bunch, starts_even, divider)?;
        if section.blocks.is_empty() {
            section.blocks.push(Block::Paragraph(Paragraph::default()));
            divider.start = divider.now;
        }
        self.finish(section, division, is_first, divider)
    }

    /// Lets paragraphs of headers and footers hold from here on, on the pages that they are for.
    fn hold(
        &mut self,
        bunch: &mut Vec<(Band, Block)>,
        starts_even: bool,
        divider: &mut Divider,
    ) -> Result<(), Error> {
        for (is_footer, state) in [false, true].into_iter().zip(&mut divider.now) {
            let here = || bunch.iter().filter(|(band, _)| band.is_footer == is_footer);
            // If there is one for the first page and odd ones, and one for the first page and even ones, its number decides.
            let is_only = |band: &Band, is_even: bool| {
                band.on_first && (band.on_odd, band.on_even) == (!is_even, is_even)
            };
            let has_both =
                [true, false].iter().all(|&is_even| here().any(|(band, _)| is_only(band, is_even)));
            let is_on = |band: &Band, slot: usize| match slot {
                ODD => band.on_odd,
                EVEN => band.on_even,
                _ => band.on_first && !(has_both && is_only(band, !starts_even)),
            };
            let mut last: Option<(usize, usize)> = None;
            for slot in [ODD, EVEN, FIRST] {
                if !here().any(|(band, _)| is_on(band, slot)) {
                    continue;
                }
                let is_as = |other: usize| here().all(|(band, _)| is_on(band, other) == is_on(band, slot));
                let group = match last.filter(|&(other, _)| is_as(other)) {
                    Some((_, group)) => group,
                    None => {
                        let on = here().filter(|(band, _)| is_on(band, slot));
                        let blocks: Vec<Block> = on.map(|(_, block)| block.clone()).collect();
                        self.budget.work(bunch.len())?;
                        self.budget.memory(blocks.len() * size_of::<Block>())?;
                        divider.groups.push(blocks);
                        divider.groups.len() - 1
                    }
                };
                state[slot].group = group;
                last = Some((slot, group));
            }
        }
        bunch.clear();
        Ok(())
    }

    fn section(&mut self, division: &Division, is_first: bool) -> Section {
        Section {
            start: match division.start {
                0 if !is_first => SectionStart::Continuous,
                1 if !is_first => SectionStart::Column,
                3 => SectionStart::OddPage,
                4 => SectionStart::EvenPage,
                _ => SectionStart::Page,
            },
            page: self.page,
            columns: Columns {
                count: u16::from(division.columns.max(1)),
                gap: if division.columns > 1 {
                    Length::twips(division.gap.into())
                } else {
                    Columns::default().gap
                },
                ..Columns::default()
            },
            page_numbers: match division.numbers {
                1 => NumberKind::UpperRoman,
                2 => NumberKind::LowerRoman,
                3 => NumberKind::UpperLetter,
                4 => NumberKind::LowerLetter,
                _ => NumberKind::Decimal,
            },
            ..Section::default()
        }
    }

    /// Gives a section its headers and footers.
    fn finish(
        &mut self,
        mut section: Section,
        division: &Division,
        is_first: bool,
        divider: &mut Divider,
    ) -> Result<(), Error> {
        let state = divider.start;
        for slots in &state {
            section.first_page_differs |=
                is_first && !self.is_same(&divider.groups, slots[FIRST], slots[ODD])?;
            divider.even_pages_differ |= !self.is_same(&divider.groups, slots[EVEN], slots[ODD])?;
        }
        for (is_footer, slots) in state.iter().enumerate() {
            let mut bands = Bands::default();
            let known = &mut divider.known[is_footer];
            for (slot, out) in [&mut bands.other, &mut bands.even, &mut bands.first].into_iter().enumerate() {
                let was = std::mem::replace(&mut known[slot], slots[slot]);
                if slot == FIRST && !section.first_page_differs {
                    known[slot] = was;
                    continue;
                }
                if self.is_same(&divider.groups, was, slots[slot])? {
                    continue;
                }
                let mut blocks = divider.groups[slots[slot].group].clone();
                self.budget.memory(blocks.len() * size_of::<Block>())?;
                self.budget.work(blocks.len())?;
                if let Some((left, is_before)) = slots[slot].number {
                    let at = if is_before { 0 } else { blocks.len() };
                    blocks.insert(at, Block::Paragraph(page_number(left)));
                }
                *out = Some(blocks);
            }
            if slots.iter().any(|slot| slot.number.is_some() && slot.group == 0) {
                let top = Length::twips(division.number_top.into());
                match is_footer {
                    0 => section.page.header = top,
                    _ => section.page.footer = (section.page.height - top).max(Length::ZERO),
                }
            }
            *(if is_footer == 1 { &mut section.footers } else { &mut section.headers }) = bands;
        }
        let has_bands = state.iter().flatten().any(|slot| slot.group != 0);
        if division.fixed != 0 && has_bands && is_first {
            self.lose(What::Header, How::Approximated);
        }
        self.budget.memory(size_of::<Section>())?;
        self.document.sections.push(section);
        Ok(())
    }

    /// Whether two headers have the same in them.
    fn is_same(&mut self, groups: &[Vec<Block>], a: Running, b: Running) -> Result<bool, Error> {
        let is_same = a == b || a.number == b.number && groups[a.group] == groups[b.group];
        // Those that are not the same are mostly found out soon.
        self.budget.work(1 + if is_same { groups[a.group].len() } else { 0 })?;
        Ok(is_same)
    }
}

/// The number that Word itself puts on each page, so far from the margin.
fn page_number(left: Length) -> Paragraph {
    let field = Field { kind: FieldKind::PageNumber, result: Vec::new() };
    Paragraph {
        props: ParaProps { left: some(left), ..ParaProps::default() },
        inlines: vec![Inline::new(InlineKind::Field(field))],
        ..Paragraph::default()
    }
}
