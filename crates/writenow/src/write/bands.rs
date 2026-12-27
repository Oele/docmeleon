//! The page, and its headers and footers.

use docmeleon_packing::print_record;

use super::*;
use crate::file::setup_of_bytes;
use crate::read::{RECORD, SETUP};

/// The headers and the footers that hold, each for odd pages and for even ones.
#[derive(Clone, Default)]
pub(super) struct Bands<'a>([[Option<&'a [Block]>; 2]; 2]);

/// So high is a line of which nothing is said.
const PLAIN_LINE: i64 = 16;

fn is_same(a: Option<&[Block]>, b: Option<&[Block]>) -> bool {
    match (a, b) {
        // Most are the very same, and one can be long.
        (Some(a), Some(b)) => std::ptr::eq(a, b) || a == b,
        (None, None) => true,
        _ => false,
    }
}

impl<'a> Bands<'a> {
    /// What brings in those of `other` where these hold.
    pub(super) fn marks_to(&self, other: &Bands<'a>) -> Vec<Mark<'a>> {
        let mut marks = Vec::new();
        for (is_footer, (now, then)) in [false, true].into_iter().zip(self.0.iter().zip(&other.0)) {
            let differs = [0, 1].map(|side| !is_same(now[side], then[side]));
            if differs != [false; 2] && is_same(then[0], then[1]) {
                marks.push((is_footer, Pages::All, then[0]));
                continue;
            }
            for (side, pages) in [Pages::Odd, Pages::Even].into_iter().enumerate() {
                if differs[side] {
                    marks.push((is_footer, pages, then[side]));
                }
            }
        }
        marks
    }
}

fn key(is_footer: bool, blocks: Option<&[Block]>) -> BandKey {
    (is_footer, blocks.map(|blocks| (blocks.as_ptr() as usize, blocks.len())))
}

/// Whether there is something to see of a header or a footer.
fn shows(blocks: &[Block]) -> bool {
    blocks.iter().any(|block| match block {
        Block::Paragraph(p) => !p.is_empty(),
        Block::Table(_) => true,
    })
}

impl<'a> Writer<'a> {
    /// The headers and footers of a section's first page and those of its others, if the ones before it are these.
    pub(super) fn bands_of(&self, section: &'a Section, before: &Bands<'a>) -> (Bands<'a>, Bands<'a>) {
        let full = |blocks: &'a Vec<Block>| Some(&blocks[..]).filter(|blocks| shows(blocks));
        let mut others = before.clone();
        let mut first = Bands::default();
        for (kind, bands) in [&section.headers, &section.footers].into_iter().enumerate() {
            let sides = &mut others.0[kind];
            if let Some(blocks) = &bands.other {
                sides[0] = full(blocks);
            }
            match &bands.even {
                _ if !self.document.even_pages_differ => sides[1] = sides[0],
                Some(blocks) => sides[1] = full(blocks),
                None => {}
            }
            first.0[kind] = [bands.first.as_ref().and_then(full); 2];
        }
        (if section.first_page_differs { first } else { others.clone() }, others)
    }

    /// Makes the headers and footers that are not made yet.
    pub(super) fn make_bands(&mut self, bands: &Bands<'a>) -> Result<(), Error> {
        for (sides, is_footer) in bands.0.iter().zip([false, true]) {
            for &blocks in sides {
                if !self.made_bands.contains_key(&key(is_footer, blocks)) {
                    let text = self.band(is_footer, blocks)?;
                    self.made_bands.insert(key(is_footer, blocks), text);
                }
            }
        }
        Ok(())
    }

    /// One that is made.
    fn made(&mut self, is_footer: bool, blocks: Option<&'a [Block]>) -> Result<Text, Error> {
        let text = self.made_bands.get(&key(is_footer, blocks)).cloned().unwrap_or_default();
        self.budget.memory(size_of::<Text>() + size_of_val(&text.items[..]))?;
        Ok(text)
    }

    /// Writes the header and the footer that the document starts with, and gives what holds then.
    pub(super) fn first_bands(&mut self, bands: &Bands<'a>) -> Result<Bands<'a>, Error> {
        let mut now = Bands::default();
        for (kind, is_footer) in [(0, false), (1, true)] {
            let blocks = bands.0[kind][0];
            let mut text = self.made(is_footer, blocks)?;
            if !is_footer && blocks.is_some() {
                self.start_plainly(&mut text);
            }
            self.bands.push(text);
            now.0[kind] = [blocks; 2];
        }
        Ok(now)
    }

    /// Lets the empty lines above a file's first header start with one that has no look, if there is room for that. WriteNow 4
    /// forgets how the first paragraph of that header looks. In a later header such a line would look as the text before it.
    fn start_plainly(&self, text: &mut Text) {
        let away = self.document.sections.first().map_or(0, |section| points(section.page.header));
        if !self.is_old || self.own_page || away < 2 * PLAIN_LINE {
            return;
        }
        if let Some(Item::Ruler(ruler)) = text.items.first_mut() {
            ruler.spacing -= PLAIN_LINE as u16;
            text.items.insert(0, Item::Letters(b"\r".to_vec()));
        }
    }

    /// Writes the headers and footers that this place in the text brings in.
    pub(super) fn put_marks(&mut self, look: Look) -> Result<(), Error> {
        for (is_footer, pages, blocks) in std::mem::take(&mut self.marks) {
            let text = self.made(is_footer, blocks)?;
            self.bands.push(text);
            self.band_pages.push(pages);
            self.out.look(look);
            self.out.item(if is_footer { Item::Footer } else { Item::Header });
        }
        Ok(())
    }

    /// Writes a header or a footer; none for one that is empty.
    fn band(&mut self, is_footer: bool, blocks: Option<&'a [Block]>) -> Result<Text, Error> {
        let room = i64::from(if is_footer { self.setup.footer } else { self.setup.header });
        let style = own_style(is_footer);
        let after = std::mem::take(&mut self.after);
        let main = std::mem::replace(&mut self.out, Out::new(Kind::Band, style));
        let page = Frame { width: self.setup.width.into(), ..self.column };
        let frame = std::mem::replace(&mut self.frame, page);
        let (look, ruler) = self.body.clone();
        let ruler = Ruler { style, alignment: crate::items::Alignment::Center, ..ruler };
        // Empty lines as a new document has them, as far as there is room for them.
        let lines = ((room - 1) / high(&ruler, look.size)).clamp(1, 4);
        match blocks {
            Some(blocks) => self.blocks(blocks)?,
            None => {
                for _ in 0..lines {
                    self.line(Vec::new(), &ruler, &[], look, Space::default())?;
                }
            }
        }
        self.end_table()?;
        if self.out.texts.is_empty() {
            self.empty()?;
        }
        let mut text = std::mem::replace(&mut self.out, main).joined();
        if self.own_page && is_footer && self.away[1] > 0 {
            // That is how high it was.
            text.height = (room - self.away[1]).max(0) as u32;
        }
        let height = i64::from(text.height);
        // WriteNow's header starts at the top of the paper, and its footer at the top of the room for it.
        let away = match (blocks, is_footer) {
            _ if self.own_page => 0,
            (None, _) => 0,
            (_, false) => self.away[0],
            (_, true) => room - height - self.away[1],
        };
        if away >= 4 {
            self.lose_all(What::Header, How::Approximated);
            let away = if self.is_old { away } else { away.min(1000) };
            let mut empty = self.empty_lines(away, look, &ruler);
            // What comes after it has its own look, or it is that of a file's first text.
            empty.extend(std::mem::take(&mut text.items));
            text.items = empty;
            text.height = text.height.saturating_add(away as u32);
        }
        if self.is_old && (!self.own_page || self.setup.fixed) {
            // There a header is as high as its text, and the text of the page starts below it.
            let left = room - 1 - i64::from(text.height);
            if left > 0 {
                text.items.extend(self.empty_lines(left, look, &ruler));
                text.height = text.height.saturating_add(left as u32);
            }
        }
        (self.after, self.frame) = (after, frame);
        self.needs[usize::from(is_footer)] =
            self.needs[usize::from(is_footer)].max(i64::from(text.height) + 1);
        Ok(text)
    }

    /// Lines without anything, together so high.
    fn empty_lines(&self, high: i64, look: Look, ruler: &Ruler) -> Vec<Item> {
        let most = if self.is_old { 255 } else { 1000 };
        let mut out = Vec::new();
        let mut left = high;
        while left > 0 {
            let ruler = Ruler { spacing: left.min(most) as u16, fixed: true, ..ruler.clone() };
            left -= most;
            out.extend([Item::Ruler(ruler), Item::Look(look), Item::Letters(b"\r".to_vec())]);
        }
        out
    }

    /// Takes the page of the first section. If it is still what the document says is WriteNow's own, all of that holds.
    pub(super) fn set_up(&mut self, section: &Section) {
        let page = &section.page;
        let columns = section.columns.count.clamp(1, 40);
        let own = |key: &str| {
            let mut all = section.own.iter().filter(|own| own.format == crate::NAME && own.key == key);
            all.next().map(|own| &own.data[..])
        };
        let apart = |wrap: u16| Length::new(i64::from(wrap) + 7, Unit::HALF_POINT);
        let is_so = |own: &Setup| {
            let across = Unit::per_inch(own.across.into());
            let [first, last] = own.binding.map(|n| Length::new(n.into(), across));
            let rooms = [own.header, own.footer].map(|n| Length::points(n.into()) + apart(own.wrap));
            (page.width, page.height, page.gutter)
                == (
                    Length::new(own.width.into(), across) + first + last,
                    Length::points(own.height.into()),
                    first,
                )
                && columns == u16::from(own.columns)
                && [page.margins.top, page.margins.bottom] == rooms
                && last <= page.margins.right
        };
        let whole = |length: Length, most: i64| points(length).clamp(0, most) as u16;
        let own = own(SETUP).and_then(setup_of_bytes).filter(is_so);
        let is_own = own.is_some();
        let gap = section.columns.gap;
        let [top, bottom] = [page.margins.top, page.margins.bottom];
        let mut binding = [page.gutter, Length::ZERO];
        if let Some(own) = own {
            let across = Unit::per_inch(own.across.into());
            binding = own.binding.map(|n| Length::new(n.into(), across));
            self.setup = own;
        } else {
            if columns > 1 {
                // On each side of a column is half of the room between two.
                let left = page.gutter + page.margins.left;
                let half = Length::points(points(gap) / 2);
                binding[0] = (left - half).max(Length::ZERO);
                binding[1] = (page.margins.right - (gap - (left - binding[0]))).max(Length::ZERO);
            }
            // With this the text is in whole points from the paper's edges, if the margins are so.
            let is_whole = |length: Length| Length::points(points(length)) == length;
            let least = points(top.min(bottom));
            let wrap = if least < 33 {
                (2 * (least - 17) - 7).clamp(6, 24) as u16
            } else if is_whole(top) && is_whole(bottom) {
                25
            } else {
                24
            };
            let (width, height) = (whole(page.width, 30_000).max(72), whole(page.height, 30_000).max(72));
            self.setup = Setup {
                height,
                wrap,
                header: whole(top - apart(wrap), 15_000),
                footer: whole(bottom - apart(wrap), 15_000),
                reach: [31, 30, height as i16 - 31, width as i16 - 30],
                ..Setup::default()
            };
        }
        let first_page = section.first_page.unwrap_or(1);
        self.setup.first_page = u16::try_from(first_page).unwrap_or_else(|_| {
            self.lose_all(What::Section, How::Dropped);
            1
        });
        self.setup.binding = binding.map(|n| whole(n, 10_000));
        self.setup.across = 72;
        self.setup.columns = columns as u8;
        self.setup.alternate = self.document.mirrored_margins;
        let sides: Length = binding[0] + binding[1];
        self.setup.width = whole(page.width - sides, 30_000).max(72);
        let left = page.gutter + page.margins.left - binding[0];
        let right = if columns > 1 { gap - left } else { page.margins.right - binding[1] };
        self.column = Frame { left, right, width: self.setup.column().into() };
        self.frame = self.column;
        if section.columns.line && columns > 1 {
            self.lose_all(What::Section, How::Dropped);
        }
        self.own_page = is_own;
        self.page_height();
    }

    /// Finds out how high the text of a page can be.
    fn page_height(&mut self) {
        let Setup { height, header, footer, wrap, .. } = self.setup;
        self.page = (i64::from(height) - i64::from(header) - i64::from(footer) - i64::from(wrap) - 7).max(36);
    }

    /// The room for the headers and footers, once it is known how much they need.
    pub(super) fn rooms(&mut self) {
        if self.own_page {
            return;
        }
        let given = [self.setup.header, self.setup.footer].map(i64::from);
        // As high as the page says, or higher if there is more in one.
        let most = i64::from(self.setup.height) / 2 - 36;
        let rooms = [0, 1].map(|i| given[i].max(self.needs[i]).min(most.max(given[i])));
        [self.setup.header, self.setup.footer] = rooms.map(|n| n as u16);
        // WriteNow gives them the room that they need, unless it was set.
        self.setup.fixed = !self.is_old && rooms != self.needs;
        self.page_height();
    }

    /// The print record: the document's own, if the page is still that of WriteNow.
    pub(super) fn record(&self, section: &Section) -> Vec<u8> {
        let own = section.own.iter().find(|own| own.format == crate::NAME && own.key == RECORD);
        match own.filter(|own| self.own_page && own.data.len() == print_record::LENGTH) {
            Some(own) => own.data.to_vec(),
            None => print_record::new(section.page.width, section.page.height, [Length::points(31); 2]),
        }
    }
}
