//! Pages: paper, margins, headers and footers, columns.

use super::*;
use crate::build::pages::is_blank;
use crate::codes::shows;

/// The room that WordPerfect leaves between a header or a footer and the text.
const APART: i32 = 200;
/// A header stands where it stood if the room below it is right but for so much, or if it seems too high by a line or by an
/// eighth: how high lines are is an estimate.
const NEARLY: i32 = 60;
const LINE: i32 = 200;
/// The paper has to be at least so wide and high.
const LEAST_PAPER: i32 = 600;
/// So many columns WordPerfect has at most.
const MOST_COLUMNS: u16 = 24;

/// Which blocks a text is made of, and between what it stands.
pub(super) type Drawn = (usize, usize, [i32; 2]);

/// A header or a footer.
#[derive(Clone, Debug)]
pub(super) struct Band {
    /// 1 on all pages, 2 on odd ones, 4 on even ones.
    pages: u8,
    height: i32,
    text: Rc<Vec<u8>>,
}

impl PartialEq for Band {
    fn eq(&self, other: &Band) -> bool {
        (self.pages, self.height) == (other.pages, other.height) && self.text == other.text
    }
}

/// What codes say of pages.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Layout {
    /// How high and how wide the paper is.
    paper: [i32; 2],
    top: i32,
    bottom: i32,
    /// Header A and B, footer A and B.
    bands: [Option<Band>; 4],
}

/// The headers and the footers that hold, each on all pages, on the first and on even ones.
type Bands<'a> = [[&'a [Block]; 3]; 2];

/// How high and how wide the paper of a section is.
fn paper_of(section: &Section) -> [i32; 2] {
    [section.page.height, section.page.width].map(|side| units(side).max(LEAST_PAPER))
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
            self.set_page(section);
            let paper = paper_of(section);
            let columns = self.columns(section);
            let had_columns = self.out.has_columns;
            let is_next_column = section.start == SectionStart::Column
                && had_columns
                && self.out.frame.edges == columns.first().copied().unwrap_or_default();
            if had_columns && !is_next_column {
                self.out.flush();
                self.out.text.push(0x88);
                self.out.has_columns = false;
            }
            // Other paper starts a page.
            let is_other = self.layout.as_ref().is_some_and(|layout| layout.paper != paper);
            let is_page = !matches!(section.start, SectionStart::Continuous | SectionStart::Column);
            if i > 0 && (is_page || is_other) {
                self.out.end_with(End::Page);
            } else if is_next_column {
                self.out.end_with(End::Column);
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
            let first =
                if section.first_page_differs { Some(self.layout_of(section, &bands, true)?) } else { None };
            // On a page that goes on, headers are for the next one.
            if let Some(first) = first.filter(|first| starts_page || self.layout.as_ref() == Some(first)) {
                self.later = Some(layout).filter(|layout| *layout != first);
                self.put_layout(first);
            } else {
                self.put_layout(layout);
            }
            if let SectionStart::EvenPage | SectionStart::OddPage = section.start {
                let is_odd = section.start == SectionStart::OddPage;
                self.out.put(&Code::Group(0xd3, 7, &[1, 0, is_odd.into()]));
            }
            if let Some(number) = section.first_page {
                let [low, high] = (number.min(0x7fff) as u16).to_le_bytes();
                self.out.put(&Code::Group(0xd3, 4, &[1, 0, low, high, 0, 0]));
            }
            self.out.frame = self.page_frame();
            if columns.len() > 1 {
                self.out.frame = Frame { edges: columns[0], is_fixed: true };
                if !is_next_column {
                    self.put_columns(&columns);
                }
            }
            self.starts_section = true;
            // What goes on in the next section has a next block there. Without columns there is no next one to start in.
            let goes_on = |next: &Section| match next.start {
                SectionStart::Continuous => true,
                SectionStart::Column => columns.len() < 2,
                _ => false,
            };
            let next = sections.get(i + 1).filter(|next| goes_on(next) && paper_of(next) == paper);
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
        let Columns { count, gap, .. } = section.columns;
        if count < 2 {
            return Vec::new();
        }
        if count > MOST_COLUMNS {
            self.lose(What::Section, How::Approximated);
        }
        let count = i32::from(count.min(MOST_COLUMNS));
        let [left, right] = self.page;
        // Each has a width that is more than nothing.
        let gap = units(gap).clamp(0, ((right - left) / count - 10).max(0));
        let width = (right - left - gap * (count - 1)) / count;
        let mut all: Vec<[i32; 2]> =
            (0..count).map(|i| left + i * (width + gap)).map(|left| [left, left + width]).collect();
        // What does not go into all of them the last one has.
        all.iter_mut().last().into_iter().for_each(|last| last[1] = right);
        all
    }

    fn put_columns(&mut self, columns: &[[i32; 2]]) {
        // What held before may be anything.
        let mut data = vec![0; 97];
        data.push(columns.len() as u8);
        data.extend(columns.iter().flatten().flat_map(|&place| held::word(place).to_le_bytes()));
        data.resize(194, 0);
        self.out.put(&Code::Group(0xd2, 1, &data));
        self.out.text.push(0x87);
        self.out.has_columns = true;
    }

    /// What codes have to say for the first page of a section, or for the others.
    fn layout_of(&mut self, section: &Section, bands: &Bands<'a>, is_first: bool) -> Result<Layout, Error> {
        let page = &section.page;
        let [height, width] = paper_of(section);
        let mut layout =
            Layout { paper: [height, width], top: 0, bottom: 0, bands: [None, None, None, None] };
        let sides = [(page.margins.top, page.header), (page.margins.bottom, page.footer)];
        for (i, (text_at, band_at)) in sides.into_iter().enumerate() {
            let [other, first, even] = bands[i];
            let own = if is_first {
                [(first, 1), (&[][..], 0)]
            } else if self.document.even_pages_differ {
                [(other, 2), (even, 4)]
            } else {
                [(other, 1), (&[][..], 0)]
            };
            let mut highest = 0;
            for (j, (blocks, pages)) in own.into_iter().enumerate() {
                if is_blank(blocks) {
                    continue;
                }
                let key = (blocks.as_ptr() as usize, blocks.len(), self.page);
                let (text, height) = match self.drawn.get(&key) {
                    Some(known) => known.clone(),
                    None => {
                        let (text, height) = self.story(Kind::Band, blocks, self.page_frame())?;
                        let drawn = (Rc::new(text), height);
                        self.drawn.insert(key, drawn.clone());
                        drawn
                    }
                };
                if !shows(&text) {
                    continue;
                }
                highest = highest.max(height);
                layout.bands[2 * i + j] = Some(Band { pages, height, text });
            }
            // Leaves the text where it is: the program puts it below its header.
            let most = height / 2 - LEAST_PAPER / 4;
            let (text_at, band_at) = (units(text_at).clamp(0, most), units(band_at).clamp(0, most));
            let room = text_at - band_at - APART;
            let margin = if highest == 0 {
                text_at
            } else if highest >= room - NEARLY {
                if highest <= room + LINE.max(highest / 8) {
                    highest = room.max(1);
                }
                band_at
            } else {
                self.lose(What::Header, How::Approximated);
                text_at - APART - highest
            };
            // There has to be room for text, whatever is in them.
            let height = highest.min((most - margin - APART).max(1));
            for band in layout.bands[2 * i..2 * i + 2].iter_mut().flatten() {
                band.height = height;
            }
            *[&mut layout.top, &mut layout.bottom][i] = margin;
        }
        Ok(layout)
    }

    /// Puts the codes for what is otherwise on the pages from here on.
    pub(super) fn put_layout(&mut self, layout: Layout) {
        let was = self.layout.take();
        let nothing = || Layout {
            paper: [0; 2],
            top: 2 * held::HALF_INCH,
            bottom: 2 * held::HALF_INCH,
            bands: [None, None, None, None],
        };
        let is_start = was.is_none();
        let was = was.unwrap_or_else(nothing);
        if was.paper != layout.paper {
            let data = paper(if is_start { layout.paper } else { was.paper }, layout.paper);
            self.out.put(&Code::Group(0xd0, 11, &data));
        }
        if is_start || (was.top, was.bottom) != (layout.top, layout.bottom) {
            let words = [was.top, was.bottom, layout.top, layout.bottom].map(held::word);
            self.out.put(&Code::Group(0xd0, 5, &words.map(u16::to_le_bytes).concat()));
        }
        for (i, (was, band)) in was.bands.iter().zip(&layout.bands).enumerate() {
            if was == band {
                continue;
            }
            let of = |band: &Option<Band>| band.as_ref().map_or((0, 0), |band| (band.pages, band.height));
            let mut data = Vec::new();
            for (pages, height) in [of(was), of(band)] {
                data.push(pages);
                data.extend(held::word(height).to_le_bytes());
                // Where the last one was.
                data.extend([0; 4]);
            }
            if let Some(band) = band {
                // The boxes in it, and a number that WordPerfect works out.
                data.extend([0; 4]);
                data.extend(&band.text[..]);
            }
            if !Code::Group(0xd5, i as u8, &data).put(&mut self.out.text) {
                self.lose(What::Header, How::Dropped);
            }
        }
        self.layout = Some(layout);
    }
}

/// The data of a code for paper, first as it was and then as it is.
fn paper(old: [i32; 2], new: [i32; 2]) -> Vec<u8> {
    // A name of no letters, with room for it.
    const NAME: usize = 42;
    let mut data = Vec::with_capacity(243);
    for [height, width] in [old, new] {
        // As it was asked for, and as the printer has it; the usual kind.
        for _ in 0..2 {
            data.extend(held::word(height).to_le_bytes());
            data.extend(held::word(width).to_le_bytes());
            data.push(1);
            data.extend([0; NAME]);
        }
        data.push(u8::from(width > height));
    }
    // Which of the printer's it is, and all about labels: none.
    data.resize(243, 0);
    data
}
