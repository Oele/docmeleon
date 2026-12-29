//! Sections, their pages and what stands above and below these ([MS-DOC] 2.6.4 and 2.3.3), and what is said of the whole document
//! (2.7).

use docmeleon_core::{Error, How, Length, What};
use docmeleon_text::{
    Block, Column, Columns, NoteKind, NoteNumbers, NumbersAgain, Page, Section, SectionStart, VerticalAlign,
};

use super::Reader;
use super::properties::{border, old_border};
use crate::bytes::{long, word};
use crate::fib::{Part, WORD_2002, table};
use crate::layout::layout_of;
use crate::names::{number_kind, usual_numbers};
use crate::prl::prls;
use crate::records::Places;
use docmeleon_word::Lost;

/// Before the headers and footers come the lines between the text and the notes.
const FIRST_BAND: usize = 6;

fn again(number: u16) -> NumbersAgain {
    match number {
        1 => NumbersAgain::Section,
        2 => NumbersAgain::Page,
        _ => NumbersAgain::Never,
    }
}

/// Where the numbers of levels that a section has in an old file say that those of headings start again.
const OLD_RESTART: usize = 144;

/// What a section says of its columns.
#[derive(Default)]
struct ColumnsOf {
    widths: Vec<(usize, Length)>,
    gaps: Vec<(usize, Length)>,
    is_uneven: bool,
}

impl Reader<'_> {
    /// What the document says of itself as a whole.
    pub(super) fn settings(&mut self) {
        let records = self.records;
        let bytes = records.table(table::SETTINGS);
        let document = &mut self.document;
        document.default_tab = Some(Length::points(36));
        document.footnotes = usual_numbers(NoteKind::Footnote);
        document.endnotes = usual_numbers(NoteKind::Endnote);
        layout_of(bytes, records.fib.version).keep(document);
        let bits = long(bytes, 4).unwrap_or(0);
        document.even_pages_differ = bytes.first().is_some_and(|byte| byte & 1 != 0);
        document.mirrored_margins = bits & 1 << 21 != 0;
        if let Some(tab) = word(bytes, 10).filter(|&tab| tab > 0) {
            document.default_tab = Some(Length::twips(tab.into()));
        }
        // Words are parted where the document says so, but for paragraphs that do not want it.
        document.default_paras.hyphenation = Some(bits & 1 << 12 != 0);
        if records.fib.version < WORD_2002 {
            let numbers = |bits: u16, kind: usize, usual: NoteNumbers| NoteNumbers {
                kind: word(bytes, kind).and_then(number_kind).unwrap_or(usual.kind),
                start: u32::from(bits >> 2).max(1),
                again: again(bits & 3),
            };
            if let (Some(foot), Some(end)) = (word(bytes, 2), word(bytes, 52)) {
                document.footnotes = numbers(foot, 492, document.footnotes);
                document.endnotes = numbers(end, 494, document.endnotes);
            }
        }
    }

    /// The section at this place, with its headers and footers, and without its text.
    pub(super) fn section(&mut self, at: usize) -> Result<Section, Error> {
        let records = self.records;
        let said = records.sections.get(at).map(|section| section.said.clone()).unwrap_or_default();
        let said = records.main.get(said).unwrap_or_default();
        self.budget.work(said.len())?;
        let quarter = Length::points(90);
        let inch = Length::points(72);
        let mut page = Page::default();
        (page.margins.top, page.margins.bottom) = (inch, inch);
        (page.margins.left, page.margins.right) = (quarter, quarter);
        let mut section = Section { page, ..Section::default() };
        let mut columns = ColumnsOf::default();
        let mut own = [self.document.footnotes, self.document.endnotes];
        let (mut is_restarted, mut start) = (false, None);
        let mut lost = Lost::new();
        let mut is_approximated = false;
        // In files without lists a section can say that the numbers of headings start again.
        self.main_counts.old.begin_section(
            prls(said).any(|prl| prl.code == 0xd202 && prl.operand.get(OLD_RESTART) == Some(&1)),
        );
        for prl in prls(said) {
            let on = prl.byte() != 0;
            let twips = Length::twips(prl.word().into());
            // A negative one says that the text does not make way for a high header.
            let margin = Length::twips(i64::from(prl.short()).abs());
            let page = &mut section.page;
            match prl.code {
                0x3009 => {
                    section.start = match prl.byte() {
                        0 => SectionStart::Continuous,
                        1 => SectionStart::Column,
                        3 => SectionStart::EvenPage,
                        4 => SectionStart::OddPage,
                        _ => SectionStart::Page,
                    };
                }
                0x300a => section.first_page_differs = on,
                0x500b => section.columns.count = prl.word().min(99) + 1,
                0x900c => section.columns.gap = twips,
                0x3005 => columns.is_uneven = !on,
                0xf203 | 0xf204 => {
                    let length = Length::twips(word(prl.operand, 1).unwrap_or(0).into());
                    let list = if prl.code == 0xf203 { &mut columns.widths } else { &mut columns.gaps };
                    if list.len() < 100 {
                        list.push((prl.byte().into(), length));
                    }
                }
                0x3019 => section.columns.line = on,
                0x300e => match number_kind(prl.byte().into()) {
                    Some(kind) => section.page_numbers = kind,
                    None => is_approximated = true,
                },
                0x3011 => is_restarted = on,
                0x501c => start = Some(u32::from(prl.word())),
                0x7044 => start = Some(prl.long().min(i32::MAX as u32)),
                0xb017 => page.header = twips,
                0xb018 => page.footer = twips,
                0xb01f if prl.word() > 0 => page.width = twips,
                0xb020 if prl.word() > 0 => page.height = twips,
                0xb021 => page.margins.left = margin,
                0xb022 => page.margins.right = margin,
                0x9023 => page.margins.top = margin,
                0x9024 => page.margins.bottom = margin,
                0xb025 => page.gutter = twips,
                0x301a => {
                    section.align = match prl.byte() {
                        1 => VerticalAlign::Middle,
                        3 => VerticalAlign::Bottom,
                        _ => VerticalAlign::Top,
                    };
                    is_approximated |= prl.byte() == 2;
                }
                0x5040 => own[0].kind = number_kind(prl.word()).unwrap_or(own[0].kind),
                0x5042 => own[1].kind = number_kind(prl.word()).unwrap_or(own[1].kind),
                0x503f => own[0].start = u32::from(prl.word()).max(1),
                0x5041 => own[1].start = u32::from(prl.word()).max(1),
                0x303c => own[0].again = again(prl.byte().into()),
                0x303e => own[1].again = again(prl.byte().into()),
                // Numbers of lines, a grid for the lines, lines around the page, text from right to left or from top to bottom.
                0x5015 | 0x5032 | 0x5033 => is_approximated |= prl.word() != 0,
                0x3228 => is_approximated |= on,
                0x702b..=0x702e => {
                    let line = old_border(prl.operand, &mut lost, What::Section);
                    is_approximated |= line.is_some_and(|line| line.0.is_some());
                }
                0xd234..=0xd237 => {
                    let line = border(prl.operand, &mut lost, What::Section);
                    is_approximated |= line.is_some_and(|line| line.0.is_some());
                }
                0xd227 | 0xd243 if on => self.lose(What::Revision, How::Dropped),
                _ => {}
            }
        }
        section.first_page = start.or(Some(1)).filter(|_| is_restarted);
        section.columns.uneven = uneven(&section.columns, columns);
        if is_approximated {
            self.lose(What::Section, How::Approximated);
        }
        if records.fib.version >= WORD_2002 {
            if at == 0 {
                [self.document.footnotes, self.document.endnotes] = own;
            } else if own != [self.document.footnotes, self.document.endnotes] {
                self.lose(What::Note, How::Approximated);
            }
        }
        self.bands(at, &mut section)?;
        Ok(section)
    }

    /// The headers and footers of a section: six for each.
    fn bands(&mut self, at: usize, section: &mut Section) -> Result<(), Error> {
        let records = self.records;
        let places = Places::new(records.table(table::BANDS), 0);
        let (start, end) = records.fib.part(Part::Bands);
        for k in 0..6 {
            let story = FIRST_BAND + 6 * at + k;
            if story >= places.len {
                break;
            }
            let [from, to] = [story, story + 1].map(|k| start.saturating_add(places.start(k)).min(end));
            if from >= to {
                continue;
            }
            // The last mark only parts it from the next one.
            let blocks: Vec<Block> = self.story(from..to - 1, Part::Bands)?;
            let bands = if matches!(k, 0 | 1 | 4) { &mut section.headers } else { &mut section.footers };
            let place = match k {
                0 | 2 => &mut bands.even,
                1 | 3 => &mut bands.other,
                _ => &mut bands.first,
            };
            *place = Some(blocks);
        }
        Ok(())
    }
}

/// Each column, if they are not all as wide.
fn uneven(columns: &Columns, own: ColumnsOf) -> Vec<Column> {
    let count = usize::from(columns.count);
    if !own.is_uneven || count < 2 {
        return Vec::new();
    }
    let mut all = vec![Column { width: Length::ZERO, gap: columns.gap }; count];
    for (at, width) in own.widths {
        if let Some(column) = all.get_mut(at) {
            column.width = width;
        }
    }
    for (at, gap) in own.gaps {
        if let Some(column) = all.get_mut(at) {
            column.gap = gap;
        }
    }
    if all.iter().any(|column| column.width == Length::ZERO) {
        return Vec::new();
    }
    all[count - 1].gap = Length::ZERO;
    all
}
