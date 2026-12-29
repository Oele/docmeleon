//! The files of version 4: an OLE file with a stream for the text, one for the header, one for the footer and one for the texts of
//! boxes. Each is cut into chunks, with a list of them at its start.

use std::sync::Arc;

use docmeleon_core::{Budget, Error, Length};
use docmeleon_packing::ole::Ole;
use docmeleon_text::{Alignment, Page, Sides};

use crate::bytes::{Bytes, long, word};
use crate::drawn::{self, COUNT, Drawn, What};
use crate::file::{
    Content, Font, Look, MAIN, Paragraph, Parts, Placed, Right, Ruler, Story, Thing, beside_text, tab,
};

/// How a stream with chunks starts.
pub(crate) const MARK: &[u8] = b"CHNKINK ";

/// Where the list of chunks starts, and how long an entry of it is.
const LIST: usize = 24;
const ENTRY: usize = 24;

/// How long a page with looks is.
const PAGE: usize = 512;

/// How many characters a page with looks has room for at most: more entries do not fit.
const MOST: usize = (PAGE - 8) / 6;

pub(crate) fn parts(data: &[u8], budget: &mut Budget) -> Result<Parts, Error> {
    let ole = Ole::open(data, budget)?;
    let mut damaged = usize::from(!ole.is_whole());
    let Some(main) = Stream::open(&ole, MAIN, &mut damaged, budget)? else {
        return Err(Error::NotThisFormat);
    };
    let settings = Settings::of(&main);
    // Works keeps no other names than these in its folder.
    let name = |of: &str| ole.names().find(|name| name.starts_with(of)).map(String::from);
    let frames = match name("MacWorks/QFrm") {
        Some(name) => Stream::open(&ole, &name, &mut damaged, budget)?,
        None => None,
    };
    let frames = match &frames {
        Some(frames) => frames.paragraphs(&mut damaged, budget)?,
        None => Vec::new(),
    };
    let mut bands = [None, None];
    for (band, of) in bands.iter_mut().zip(["MacWorks/QHdr", "MacWorks/QFtr"]) {
        let bit = if of.ends_with("QHdr") { 0x10 } else { 0x20 };
        let Some(name) = name(of).filter(|_| settings.flags & bit != 0) else { continue };
        if let Some(stream) = Stream::open(&ole, &name, &mut damaged, budget)? {
            let height = Settings::of(&stream).height;
            *band = Some((stream.story(&[], &mut damaged, budget)?, height));
        }
    }
    let story = main.story(&frames, &mut damaged, budget)?;
    let mut page = settings.page;
    let [header, footer] = bands;
    let height = |band: &Option<(Story, Length)>| band.as_ref().map_or(Length::ZERO, |band| band.1);
    page.header = beside_text(page.margins.top, height(&header));
    page.footer = beside_text(page.margins.bottom, height(&footer));
    Ok(Parts {
        page,
        default_tab: settings.default_tab,
        main: story,
        header: header.map(|band| band.0),
        footer: footer.map(|band| band.0),
        damaged,
    })
}

/// A stream, and where its chunks are.
struct Stream {
    data: Vec<u8>,
    chunks: Vec<([u8; 4], usize, usize)>,
}

/// What the chunk `DOP ` says.
struct Settings {
    page: Page,
    height: Length,
    default_size: u16,
    default_tab: Length,
    flags: u16,
}

/// A paragraph, and which characters of its stream it has.
struct Found {
    paragraph: Paragraph,
    start: usize,
    end: usize,
}

/// What a page with looks says up to a place in the stream.
type Said = (usize, Vec<u8>);

impl Stream {
    fn open(
        ole: &Ole<'_>,
        name: &str,
        damaged: &mut usize,
        budget: &mut Budget,
    ) -> Result<Option<Stream>, Error> {
        let Some(stream) = ole.stream(name, budget)? else { return Ok(None) };
        if !stream.data.starts_with(MARK) {
            *damaged += 1;
            return Ok(None);
        }
        *damaged += usize::from(!stream.is_whole);
        budget.memory(stream.data.len())?;
        let data = stream.data.into_owned();
        let mut chunks = Vec::new();
        let mut at = LIST;
        // Each part of the list has bytes of its own.
        for _ in 0..data.len() / 8 {
            budget.work(1)?;
            let (Some(count), Some(next)) = (word(&data, at + 2), long(&data, at + 4)) else {
                *damaged += 1;
                break;
            };
            let entries = data.get(at + 8..).unwrap_or(&[]).as_chunks::<ENTRY>().0;
            *damaged += usize::from(entries.len() < count.into());
            for entry in entries.iter().take(count.into()) {
                budget.memory(size_of::<([u8; 4], usize, usize)>())?;
                let long = |at: usize| long(entry, at).unwrap_or(0);
                let start = long(16).min(data.len());
                let end = start.saturating_add(long(20)).min(data.len());
                *damaged += usize::from(end - start < long(20));
                chunks.push(([entry[2], entry[3], entry[4], entry[5]], start, end));
            }
            if next <= at || next >= data.len() {
                break;
            }
            at = next;
        }
        Ok(Some(Stream { data, chunks }))
    }

    fn all(&self, name: &[u8; 4]) -> impl Iterator<Item = &[u8]> {
        self.chunks
            .iter()
            .filter(move |chunk| chunk.0 == *name)
            .map(|&(_, start, end)| &self.data[start..end])
    }

    fn chunk(&self, name: &[u8; 4]) -> &[u8] {
        self.all(name).next().unwrap_or(&[])
    }

    /// The fonts, by the numbers that looks have for them.
    fn fonts(&self, budget: &mut Budget) -> Result<Vec<Font>, Error> {
        let chunk = self.chunk(b"FONT");
        let list = chunk.get(2..).unwrap_or(&[]);
        let count = usize::from(word(list, 0).unwrap_or(0)).min(list.len() / 2);
        let mut fonts = Vec::new();
        for number in 0..count {
            // Where it is, counted from the first of these places.
            let font =
                word(list, 8 + 2 * number).and_then(|at| list.get(8 + usize::from(at)..)).and_then(|font| {
                    let mut font = Bytes::new(font);
                    let len = usize::from(font.byte()?);
                    let name = docmeleon_packing::charset::mac_roman_text(font.take(len)?);
                    Some(Font {
                        number: font.word()?,
                        name: Some(name).filter(|n| !n.is_empty()).map(Arc::from),
                    })
                });
            let font = font.unwrap_or(Look::default().font);
            budget.memory(size_of::<Font>() + font.name.as_ref().map_or(0, |name| name.len()))?;
            fonts.push(font);
        }
        Ok(fonts)
    }

    /// What the pages with this name say of the text, in its order.
    fn said(&self, name: &[u8; 4], damaged: &mut usize, budget: &mut Budget) -> Result<Vec<Said>, Error> {
        let mut out: Vec<(usize, Said)> = Vec::new();
        for page in self.all(name) {
            let count = usize::from(word(page, 0).unwrap_or(0));
            if count > MOST || page.len() < 8 + 6 * count {
                *damaged += 1;
                continue;
            }
            let mut start = long(page, 4).unwrap_or(0);
            for number in 0..count {
                budget.work(1)?;
                let end = long(page, 8 + 4 * number).unwrap_or(0);
                let place = usize::from(word(page, 8 + 4 * count + 2 * number).unwrap_or(0));
                let len = page.get(place).map_or(0, |&len| usize::from(len));
                let said = if place == 0 { Some(&[][..]) } else { page.get(place + 1..place + 1 + len) };
                *damaged += usize::from(said.is_none());
                let said = said.unwrap_or(&[]);
                budget.memory(size_of::<(usize, Said)>() + said.len())?;
                out.push((start, (end, said.to_vec())));
                start = end;
            }
        }
        budget.work(out.len().saturating_mul(16))?;
        out.sort_by_key(|(start, _)| *start);
        Ok(out.into_iter().map(|(_, said)| said).collect())
    }

    fn paragraphs(&self, damaged: &mut usize, budget: &mut Budget) -> Result<Vec<Found>, Error> {
        let Some(&(_, start, end)) = self.chunks.iter().find(|chunk| chunk.0 == *b"TEXT") else {
            *damaged += 1;
            return Ok(Vec::new());
        };
        let text = &self.data[start..end];
        budget.work(text.len())?;
        let fonts = self.fonts(budget)?;
        let size = Settings::of(self).default_size;
        let mut looks = Vec::new();
        for (end, said) in self.said(b"FDPC", damaged, budget)? {
            budget.work(said.len())?;
            budget.memory(size_of::<(usize, Look, bool)>())?;
            let (look, is_token) = look(&said, &fonts, size, damaged);
            looks.push((end.saturating_sub(start), look, is_token));
        }
        let mut rulers = Vec::new();
        for (end, said) in self.said(b"FDPP", damaged, budget)? {
            budget.work(said.len())?;
            let (ruler, new_page) = ruler(&said, damaged);
            budget.memory(size_of::<Ruler>() + size_of_val(&ruler.tabs[..]) + 24)?;
            rulers.push((end.saturating_sub(start), Arc::new(ruler), new_page));
        }
        let plain =
            Look { font: fonts.first().cloned().unwrap_or(Look::default().font), size, ..Look::default() };
        let usual = (usize::MAX, plain, false);
        let (mut look, mut ruler) = (0, 0);
        let mut out: Vec<Found> = Vec::new();
        let mut at = 0;
        while at < text.len() {
            let len = text[at..].iter().position(|&byte| byte == b'\r');
            let end = len.map_or(text.len(), |len| at + len);
            while rulers.get(ruler).is_some_and(|(to, ..)| *to <= at) {
                ruler += 1;
            }
            budget.memory(size_of::<Found>())?;
            let (of, new_page) =
                rulers.get(ruler).map_or_else(Default::default, |(_, ruler, new)| (ruler.clone(), *new));
            let mut paragraph =
                Paragraph { ruler: of, new_page: new_page && !out.is_empty(), ..Paragraph::default() };
            let mut from = at;
            loop {
                while looks.get(look).is_some_and(|(to, ..)| *to <= from) {
                    look += 1;
                }
                let (to, look, is_token) = looks.get(look).unwrap_or(&usual);
                if from >= end {
                    paragraph.end = look.clone();
                    break;
                }
                let to = (*to).min(end);
                if *is_token {
                    for place in from..to {
                        let content = self.token(place).unwrap_or(Content::Other(0));
                        paragraph.push(look, content, budget)?;
                    }
                } else {
                    paragraph.text(look, &text[from..to], budget)?;
                }
                from = to;
            }
            out.push(Found { paragraph, start: at, end: end + 1 });
            at = end + 1;
        }
        Ok(out)
    }

    /// What Works fills in at a place of the text.
    fn token(&self, place: usize) -> Option<Content> {
        let tokens = self.chunk(b"TOKN");
        let (count, size) = (usize::from(word(tokens, 0)?), usize::from(word(tokens, 2)?));
        let number = (0..count).find(|&n| long(tokens, 6 + 4 * n) == Some(place))?;
        Some(match word(tokens, 10 + 4 * count + size * number)? {
            4 => Content::PageNumber,
            other => Content::Other(other),
        })
    }

    /// The text and what is drawn on it. The texts of boxes are in `frames`.
    fn story(&self, frames: &[Found], damaged: &mut usize, budget: &mut Budget) -> Result<Story, Error> {
        let found = self.paragraphs(damaged, budget)?;
        let mut drawn = Vec::new();
        if let Some(list) = self.chunk(b"RBDR").get(COUNT[1]..) {
            let mut bytes = Bytes::new(list);
            let count = bytes.word().unwrap_or(0);
            let is_whole = drawn::list(&mut bytes, count, false, 1, &mut drawn, budget)?;
            *damaged += usize::from(!is_whole);
        }
        // The text of each box starts where that of the one before it ends.
        budget.memory(2 * drawn.len() * size_of::<usize>())?;
        let mut ends: Vec<usize> = drawn.iter().filter_map(Drawn::frame).collect();
        ends.sort_unstable();
        let pages = self.pages();
        let mut placed = Vec::new();
        for Drawn { page, top, left, size, what } in drawn {
            let thing = match what {
                What::Thing(thing) => thing,
                What::Frame(end) => {
                    let start =
                        ends[..ends.partition_point(|&other| other < end)].last().copied().unwrap_or(0);
                    let first = frames.partition_point(|found| found.start < start);
                    let last = frames.partition_point(|found| found.end <= end).max(first);
                    let frames = &frames[first..last];
                    budget.work(frames.len())?;
                    for found in frames {
                        let pieces = &found.paragraph.pieces;
                        budget.memory(
                            size_of::<Paragraph>() + size_of_val(&pieces[..]) + found.end - found.start,
                        )?;
                    }
                    Thing::Text(frames.iter().map(|found| found.paragraph.clone()).collect())
                }
            };
            budget.work(found.len())?;
            let page = usize::from(page).clamp(1, pages.len().max(1));
            let start = pages.get(page - 1).copied().unwrap_or(0);
            let end = pages.get(page).copied().unwrap_or(usize::MAX);
            let beside = beside(&found, start, end, top);
            placed.push(((beside, top, left), Placed { beside, left, size, thing }));
        }
        budget.memory(placed.len() * size_of::<Placed>())?;
        placed.sort_by_key(|(place, _)| *place);
        let paragraphs = found.into_iter().map(|found| found.paragraph).collect();
        Ok(Story { paragraphs, placed: placed.into_iter().map(|(_, placed)| placed).collect() })
    }

    /// Where the pages start in the text.
    fn pages(&self) -> Vec<usize> {
        let chunk = self.chunk(b"PGD ");
        let count = usize::from(word(chunk, 0).unwrap_or(0));
        (0..count).map_while(|n| long(chunk, 6 + 4 * n)).collect()
    }
}

/// The paragraph that is so many points down its page, of those between two places in the text. The file does not say how high
/// lines are: this is about where it will be.
fn beside(found: &[Found], start: usize, end: usize, top: i32) -> usize {
    let first = found.partition_point(|found| found.end <= start);
    let last = found.len().saturating_sub(1);
    let mut down = 0;
    for (number, found) in found.iter().enumerate().skip(first).take_while(|(_, found)| found.start < end) {
        let look = found.paragraph.pieces.first().map_or(&found.paragraph.end, |piece| &piece.look);
        let size = i32::from(look.size.min(200));
        // About half as wide as high, on six inches.
        let lines = 1 + ((found.end - found.start) as i32).saturating_mul(size) / (2 * 450);
        let line = size * 5 / 4 * i32::from(found.paragraph.ruler.spacing) / 2;
        down += lines.saturating_mul(line).min(10_000);
        if down > top {
            return number;
        }
    }
    found.partition_point(|found| found.start < end).saturating_sub(1).min(last)
}

impl Settings {
    fn of(stream: &Stream) -> Settings {
        let points = |n: u16| Length::points(n.into());
        let default = Page::default();
        let (mut paper, mut margins) = ([default.width, default.height], default.margins);
        let mut settings = Settings {
            page: default,
            height: Length::ZERO,
            default_size: 12,
            default_tab: Length::points(36),
            flags: 0,
        };
        let mut bytes = Bytes::new(stream.chunk(b"DOP ").get(1..).unwrap_or(&[]));
        while let Some(code) = bytes.byte() {
            if matches!(code, 0x51 | 0x5f | 0x67) {
                bytes.byte();
                continue;
            }
            // From 0x6c on nothing is known, and up to the end nothing is there.
            let Some(value) = bytes.word().filter(|_| (0x41..0x6c).contains(&code)) else { break };
            match code {
                0x41 => paper[0] = points(value),
                0x42 => paper[1] = points(value),
                0x43 => margins.top = points(value),
                0x44 => margins.left = points(value),
                0x45 => margins.bottom = points(value),
                0x46 => margins.right = points(value),
                0x48 if (1..=1000).contains(&value) => settings.default_size = value,
                0x4c if value > 0 => settings.default_tab = points(value),
                0x62 => settings.flags = value,
                _ => {}
            }
        }
        settings.height = paper[1];
        let [width, height] = paper;
        let Sides { top, right, bottom, left } = margins;
        let least = Length::points(18);
        if left + right + least <= width && top + bottom + least <= height {
            settings.page = Page { width, height, margins, ..default };
        }
        settings
    }
}

/// What is said of characters: codes, each with one or two bytes after it.
fn look(said: &[u8], fonts: &[Font], size: u16, damaged: &mut usize) -> (Look, bool) {
    let font = |number: usize| fonts.get(number).cloned().unwrap_or(Look::default().font);
    let mut look = Look { font: font(0), size, ..Look::default() };
    let mut is_token = false;
    let mut bytes = Bytes::new(said);
    while let Some(code) = bytes.byte() {
        let is_long = matches!(code, 0x0e | 0x0f);
        let value = if is_long { bytes.word() } else { bytes.byte().map(u16::from) };
        let Some(value) = value else {
            *damaged += usize::from(code != 0);
            break;
        };
        let bit = match code {
            // Bold, italic, underlined, outlined, with a shadow.
            0x04..=0x08 => 1 << (code - 4),
            // Close together and far apart.
            0x09 | 0x0a => 0x80 << (code - 9),
            0x18 => 32,
            0x19 => 64,
            0x03 => {
                is_token = value != 0;
                continue;
            }
            0x0e => {
                look.font = font(value.into());
                continue;
            }
            0x0f => {
                look.size = value.max(1);
                continue;
            }
            // The colour, of which all files have the same, and what kind of sign it is.
            0x0c | 0x12 => continue,
            // It cannot be told how long it is.
            _ => {
                *damaged += 1;
                break;
            }
        };
        if value != 0 {
            look.style |= bit;
        }
    }
    (look, is_token)
}

/// What is said of a paragraph, and whether it starts a page.
fn ruler(said: &[u8], damaged: &mut usize) -> (Ruler, bool) {
    let mut ruler = Ruler { spacing: 2, ..Ruler::default() };
    let mut new_page = false;
    let mut bytes = Bytes::new(said);
    while let Some(code) = bytes.byte() {
        let is_long = matches!(code, 0x23..=0x27);
        let value = if is_long { bytes.word() } else { bytes.byte().map(u16::from) };
        let Some(value) = value else {
            *damaged += usize::from(code != 0);
            break;
        };
        match code {
            0x1b => {
                ruler.alignment = match value {
                    1 => Alignment::Right,
                    2 => Alignment::Center,
                    3 => Alignment::Justify,
                    _ => Alignment::Left,
                }
            }
            0x21 => new_page = value != 0,
            0x23 => {
                ruler.spacing = match value as i16 {
                    -3 => 4,
                    -2 => 3,
                    -1 => 2,
                    // Never seen.
                    _ => {
                        *damaged += 1;
                        2
                    }
                }
            }
            0x24 => ruler.first = value as i16,
            0x25 => ruler.left = value as i16,
            0x26 => ruler.right = Right::FromRight(value as i16),
            0x27 => {
                // More room follows than there are tabs, with anything in it.
                ruler.tabs = (0..value).map_while(|_| bytes.word()).map(tab).collect();
                break;
            }
            _ => {
                *damaged += 1;
                break;
            }
        }
    }
    (ruler, new_page)
}
