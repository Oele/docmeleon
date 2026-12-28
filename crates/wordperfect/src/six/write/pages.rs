//! Pages: paper, margins, headers and footers, columns.

use super::*;
use crate::build::pages::{height_of, is_blank};

/// The room that WordPerfect leaves between a header or a footer and the text if nothing is said.
const APART: i32 = 200;
/// The paper has to be at least so wide and high.
const LEAST_PAPER: i32 = 600;
/// So many columns WordPerfect has at most.
const MOST_COLUMNS: u16 = 24;

/// Which blocks a text is made of, and between what it stands.
pub(super) type Drawn = (usize, usize, [i32; 2]);

/// A header or a footer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Band {
    /// 1 on odd pages, 2 on even ones, 3 on all.
    pages: u8,
    packet: u16,
}

/// What codes say of pages.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Layout {
    /// How high and how wide the paper is.
    paper: [i32; 2],
    /// The margins above and below, and between those and the text the room next to headers and footers.
    margins: [i32; 2],
    apart: [i32; 2],
    /// Header A and B, footer A and B.
    bands: [Option<Band>; 4],
    /// The text stands in the middle.
    is_centered: bool,
    /// The kind of page numbers.
    numbers: u8,
}

/// The headers and the footers that hold, each on all pages, on the first and on even ones.
type Bands<'a> = [[&'a [Block]; 3]; 2];

/// What is kept from the first page, if that is all in which it differs: a bit for each of header A and B and footer A and B.
fn kept_away(bands: &Bands<'_>) -> Option<u8> {
    let mut kept_away = 0;
    for (i, [other, first, even]) in bands.iter().enumerate() {
        if !is_blank(first) {
            if first != other {
                return None;
            }
        } else if !is_blank(other) || !is_blank(even) {
            kept_away |= 0b1100 << (2 * i);
        }
    }
    Some(kept_away)
}

/// How high and how wide the paper of a section is.
fn paper_of(section: &Section) -> [i32; 2] {
    [section.page.height, section.page.width].map(|side| units(side).max(LEAST_PAPER))
}

/// The number of a kind of numbers, where 0 is for those that are not there too.
pub(super) fn number_kind(kind: NumberKind) -> u8 {
    match kind {
        NumberKind::LowerLetter => 1,
        NumberKind::UpperLetter => 2,
        NumberKind::LowerRoman => 3,
        NumberKind::UpperRoman => 4,
        NumberKind::Signs => 5,
        NumberKind::TwoDigits => 6,
        _ => 0,
    }
}

impl<'a> Writer<'a> {
    /// Takes over how wide the paper of a section is, and between what its text stands.
    pub(super) fn set_page(&mut self, section: &Section) {
        let page = &section.page;
        self.paper = paper_of(section)[1];
        let left = units(page.margins.left + page.gutter).clamp(0, self.paper - LEAST_PAPER / 2);
        let right = units(page.margins.right).clamp(0, self.paper - left - LEAST_PAPER / 2);
        self.page = [left, self.paper - right];
    }

    pub(super) fn page_frame(&self) -> Frame {
        Frame { edges: self.page, is_fixed: false }
    }

    pub(super) fn sections(&mut self, sections: &'a [Section]) -> Result<(), Error> {
        let mut bands: Bands<'a> = [[&[]; 3]; 2];
        for (i, section) in sections.iter().enumerate() {
            let page = &section.page;
            if page.gutter != Length::ZERO {
                self.lose(What::Section, How::Approximated);
            }
            if section.columns.line && section.columns.count > 1 {
                self.lose(What::Section, How::Dropped);
            }
            if section.align == VerticalAlign::Bottom {
                self.lose(What::Section, How::Dropped);
            }
            if number_kind(section.page_numbers) == 0 && section.page_numbers != NumberKind::Decimal {
                self.lose(What::Section, How::Approximated);
            }
            self.set_page(section);
            let paper = paper_of(section);
            let columns = self.columns(section);
            let had_columns = self.out.has_columns;
            let is_next_column = section.start == SectionStart::Column
                && had_columns
                && self.out.frame.edges == columns.first().copied().unwrap_or_default();
            if had_columns && !is_next_column {
                if self.out.is_empty_line {
                    // Else it is not a line, but where the columns end.
                    self.out.text.push(HARD_RETURN);
                }
                self.out.end = None;
                self.out.flush();
                self.put_columns(&[], false);
            }
            // Other paper starts a page.
            let is_other = self.layout.as_ref().is_some_and(|layout| layout.paper != paper);
            let is_page = !matches!(section.start, SectionStart::Continuous | SectionStart::Column);
            if i > 0 && (is_page || is_other) {
                self.end_with(End::Page);
            } else if is_next_column {
                self.end_with(End::Column);
            }
            self.out.flush();

            for (bands, own) in bands.iter_mut().zip([&section.headers, &section.footers]) {
                for (band, own) in bands.iter_mut().zip([&own.other, &own.first, &own.even]) {
                    if let Some(own) = own {
                        *band = own;
                    }
                }
            }
            let layout = self.layout_of(section, &bands, false)?;
            let starts_page = self.out.is_fresh || i == 0;
            let kept_away = kept_away(&bands).filter(|_| section.first_page_differs && starts_page);
            let first = if section.first_page_differs && kept_away.is_none() {
                Some(self.layout_of(section, &bands, true)?)
            } else {
                None
            };
            // On a page that goes on, headers are for the next one.
            if let Some(first) = first.filter(|first| starts_page || self.layout.as_ref() == Some(first)) {
                self.later = Some(layout).filter(|layout| *layout != first);
                self.put_layout(first);
            } else {
                self.put_layout(layout);
            }
            let text = &mut self.out.text;
            if let Some(kept_away) = kept_away.filter(|&kept_away| kept_away != 0) {
                put(0xd1, 0x02, &[], &[kept_away], &[0], text);
            }
            if let SectionStart::EvenPage | SectionStart::OddPage = section.start {
                let is_odd = section.start == SectionStart::OddPage;
                put(0xd3, 0x13, &[], &[is_odd.into()], &[], text);
            }
            if let Some(number) = section.first_page {
                let [low, high] = (number.min(0x7fff) as u16).to_le_bytes();
                put(0xd8, 0x02, &[], &[1, 0, low, high], &[], text);
            }
            self.out.frame = self.page_frame();
            // What goes on in the next section has a next block there. Without columns there is no next one to start in.
            let goes_on = |next: &Section| match next.start {
                SectionStart::Continuous => true,
                SectionStart::Column => columns.len() < 2,
                _ => false,
            };
            let next = sections.get(i + 1).filter(|next| goes_on(next) && paper_of(next) == paper);
            if columns.len() > 1 {
                if !is_next_column {
                    let to =
                        Held { margins: [self.page[0], self.paper - self.page[1]], ..self.out.now.clone() };
                    self.out.stand(to);
                    self.put_columns(&columns, next.is_some());
                }
                self.out.frame = Frame { edges: columns[0], is_fixed: true };
            }
            self.starts_section = true;
            self.beyond = next.and_then(|next| next.blocks.first());
            self.blocks(&section.blocks)?;
            if self.later.take().is_some() {
                // There is no text after its first paragraph.
                self.lose(What::Header, How::Dropped);
            }
        }
        Ok(())
    }

    /// Between what each column of a section stands, or nothing without columns.
    fn columns(&mut self, section: &Section) -> Vec<[i32; 2]> {
        let Columns { count, gap, ref uneven, .. } = section.columns;
        if count < 2 {
            return Vec::new();
        }
        if count > MOST_COLUMNS {
            self.lose(What::Section, How::Approximated);
        }
        let count = count.min(MOST_COLUMNS);
        let [left, right] = self.page;
        if uneven.len() == usize::from(count) {
            let mut at = left;
            let mut edges = |column: &Column| {
                let from = at;
                let to = from + units(column.width).max(1);
                at = to + units(column.gap).max(0);
                [from, to]
            };
            let all: Vec<[i32; 2]> = uneven.iter().map(&mut edges).collect();
            if all[all.len() - 1][1] <= self.paper {
                return all;
            }
            self.lose(What::Section, How::Approximated);
        }
        let count = i32::from(count);
        // Each has a width that is more than nothing.
        let gap = units(gap).clamp(0, ((right - left) / count - 10).max(0));
        let width = (right - left - gap * (count - 1)) / count;
        let mut all: Vec<[i32; 2]> =
            (0..count).map(|i| left + i * (width + gap)).map(|left| [left, left + width]).collect();
        // What does not go into all of them the last one has.
        all.iter_mut().last().into_iter().for_each(|last| last[1] = right);
        all
    }

    /// Puts the code for columns, or for their end.
    fn put_columns(&mut self, columns: &[[i32; 2]], is_balanced: bool) {
        /// What follows is in 1/1200 inch.
        const IS_FIXED: u8 = 1;
        // The kind, one line between rows of columns, and how many there are.
        let mut data = vec![u8::from(is_balanced), 0, 0, 1, 0, columns.len().max(1) as u8];
        for (i, &[from, to]) in columns.iter().enumerate() {
            if i > 0 {
                data.push(IS_FIXED);
                data.extend(held::word(from - columns[i - 1][1]).to_le_bytes());
            }
            data.push(IS_FIXED);
            data.extend(held::word(to - from).to_le_bytes());
        }
        put(0xd2, 0x02, &[], &data, &[], &mut self.out.text);
        self.out.has_columns = columns.len() > 1;
        if !self.out.is_after_table {
            self.out.after = After::Columns;
        }
    }

    /// About how high the blocks of a header are, as someone who reads the file works it out.
    fn height(&self, blocks: &[Block]) -> i32 {
        height_of(blocks, &|p, next| {
            let inlines = p.typed_label().iter().chain(&p.inlines);
            let sizes = inlines.map(|inline| self.chars_of(&inline.props, inline.style, p.style).size);
            let size = sizes
                .chain([self.chars_of(&p.mark, None, p.style).size])
                .map(|size| size.unwrap_or(Length::points(12)));
            let below = if next.is_some() { self.gap(p, next) } else { 0 };
            let spacing = self.said(p, |props| props.line_spacing).unwrap_or_default();
            (size.max().unwrap_or_default(), spacing, Length::new(below.into(), UNIT))
        })
    }

    /// What codes have to say for the first page of a section, or for the others.
    fn layout_of(&mut self, section: &Section, bands: &Bands<'a>, is_first: bool) -> Result<Layout, Error> {
        let page = &section.page;
        let paper = paper_of(section);
        let mut layout = Layout {
            paper,
            margins: [0; 2],
            apart: [APART; 2],
            bands: [None; 4],
            is_centered: section.align == VerticalAlign::Middle,
            numbers: number_kind(section.page_numbers),
        };
        let sides = [(page.margins.top, page.header), (page.margins.bottom, page.footer)];
        // There is some room for the text.
        let mut most = paper[0] - LEAST_PAPER / 2;
        for (i, (text_at, band_at)) in sides.into_iter().enumerate() {
            let [other, first, even] = bands[i];
            let own = if is_first {
                [(first, 3), (&[][..], 0)]
            } else if self.document.even_pages_differ {
                [(other, 1), (even, 2)]
            } else {
                [(other, 3), (&[][..], 0)]
            };
            let mut heights = Vec::new();
            for (j, (blocks, pages)) in own.into_iter().enumerate() {
                if is_blank(blocks) {
                    continue;
                }
                let key = (blocks.as_ptr() as usize, blocks.len(), self.page);
                let packet = match self.drawn.get(&key) {
                    Some(&known) => known,
                    None => {
                        let kind = if i == 0 { Kind::Header } else { Kind::Footer };
                        let (text, shows) = self.story(kind, blocks)?;
                        let packet = if shows { self.store.add(Packet::of_text(&text)) } else { 0 };
                        self.drawn.insert(key, packet);
                        packet
                    }
                };
                if packet == 0 {
                    continue;
                }
                heights.push(self.height(blocks));
                layout.bands[2 * i + j] = Some(Band { pages, packet });
            }

            let (text_at, band_at) = (units(text_at).clamp(0, most), units(band_at).clamp(0, most));
            layout.margins[i] = match heights.iter().max() {
                None => text_at,
                Some(&highest) => {
                    if heights.iter().any(|&height| height != highest) {
                        // The text of the pages with the other one starts higher, or ends lower.
                        self.lose(What::Header, How::Approximated);
                    }
                    // One that is higher than the room for it moves the text, as it does elsewhere.
                    layout.apart[i] = (text_at - band_at - highest).max(0);
                    band_at
                }
            };
            // A header may take more than the page, and the footer has its place all the same.
            most = (most - text_at.max(band_at)).max(paper[0] / 2 - LEAST_PAPER / 4);
        }
        Ok(layout)
    }

    /// Puts the codes for what is otherwise on the pages from here on.
    pub(super) fn put_layout(&mut self, layout: Layout) {
        let was = self.layout.take();
        let is_start = was.is_none();
        let was = was.unwrap_or(Layout {
            paper: [0; 2],
            margins: [2 * held::HALF_INCH; 2],
            apart: [APART; 2],
            bands: [None; 4],
            is_centered: false,
            numbers: 0,
        });
        let text = &mut self.out.text;
        if was.paper != layout.paper {
            put(0xd1, 0x11, &[], &paper(layout.paper), &[], text);
        }
        for i in 0..2 {
            let mut pair = |which: u8, new: i32, old: i32| {
                let [new, old] = [new, old].map(|n| held::word(n).to_le_bytes());
                put(0xd1, which, &[], &new, &old, text);
            };
            if is_start || was.margins[i] != layout.margins[i] {
                pair(i as u8, layout.margins[i], was.margins[i]);
            }
            if was.apart[i] != layout.apart[i] {
                pair(0x1a + i as u8, layout.apart[i], was.apart[i]);
            }
        }
        for (i, (was, band)) in was.bands.iter().zip(&layout.bands).enumerate() {
            if was != band {
                let (packet, pages) = band.map_or((0, 0), |band| (band.packet, band.pages));
                put(0xd6, i as u8, &[packet], &[pages], &[0, 0, 0, 0, 0, 0xff, 0xff], text);
            }
        }
        if was.is_centered != layout.is_centered {
            put(0xd1, 0x05, &[], &[layout.is_centered.into()], &[was.is_centered.into()], text);
        }
        if was.numbers != layout.numbers {
            put(0xd9, 0x02, &[], &[0, layout.numbers], &[1, was.numbers], text);
        }
        self.layout = Some(layout);
    }
}

/// The data of a code for paper.
fn paper([height, width]: [i32; 2]) -> Vec<u8> {
    // Which form of the printer's it is: none.
    let mut data = vec![0xff; 3];
    data.extend(held::word(height).to_le_bytes());
    data.extend(held::word(width).to_le_bytes());
    data.extend([0, u8::from(width > height)]);
    // The name of the kind of paper has no letters.
    data.resize(82, 0);
    data
}
