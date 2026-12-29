//! The files of versions 1 to 3: a head of 32 bytes, and then records, one for each ruler and each line of text.

use std::sync::Arc;

use docmeleon_core::{Budget, Error, Length, Unit};
use docmeleon_packing::print_record;
use docmeleon_text::{Alignment, Page, Sides, TabKind};

use crate::bytes::{Bytes, long, signed, word};
use crate::drawn::{self, COUNT, Drawn, What};
use crate::file::{
    Content, Font, Look, Paragraph, Parts, Placed, Right, Ruler, Story, Tab, Thing, Version, beside_text, tab,
};

/// Where the records start, or in version 3 the header and the footer.
const HEAD: usize = 32;

/// How many points are left between margins at least, or the settings are damaged.
const LEAST: i64 = 18;

/// Kinds of records, in the upper byte. A line has the bits after those.
const PICTURE: u8 = 1;
const SETTINGS: u8 = 2;
const DRAWN: u8 = 3;
const RULER: u8 = 0x80;
/// The paragraph ends with this line.
const ENDS: u8 = 0x20;

/// A bit of a line's first height byte: the user started a new page before it.
const NEW_PAGE: u8 = 2;

pub(crate) fn parts(data: &[u8], version: Version, budget: &mut Budget) -> Result<Parts, Error> {
    let mut reader = Reader {
        version,
        parts: Parts {
            page: Page::default(),
            default_tab: Length::points(36),
            main: Story::default(),
            header: None,
            footer: None,
            damaged: 0,
        },
        budget,
        pictures: Vec::new(),
        drawn: Vec::new(),
        heights: [0; 2],
    };
    let mut at = HEAD;
    if version == Version::Three {
        let flags = data.get(24).copied().unwrap_or(0);
        for band in 0..2 {
            if flags & 1 << band == 0 {
                continue;
            }
            let start = at + 4;
            let len = long(data, at).unwrap_or(0).min(data.len().saturating_sub(start));
            // How many records there are, and where they were in their window.
            let mut lines = Lines::default();
            let end = start + len;
            reader.records(data.get(..end).unwrap_or(&[]), start + 13, &mut lines)?;
            reader.heights[band] = lines.down;
            let story = Story { paragraphs: lines.end(reader.budget)?, placed: Vec::new() };
            *[&mut reader.parts.header, &mut reader.parts.footer][band] = Some(story);
            at = end;
        }
    }
    let mut lines = Lines::default();
    reader.records(data, at, &mut lines)?;
    reader.place(lines)?;
    let Reader { mut parts, heights: [header, footer], .. } = reader;
    let margins = parts.page.margins;
    parts.page.header = beside_text(margins.top, Length::points(header.into()));
    parts.page.footer = beside_text(margins.bottom, Length::points(footer.into()));
    Ok(parts)
}

struct Reader<'b> {
    version: Version,
    parts: Parts,
    budget: &'b mut Budget,
    /// The pictures of versions 1 and 2, with the lines that they are beside.
    pictures: Vec<(usize, Placed)>,
    drawn: Vec<Drawn>,
    /// Those of the header and the footer.
    heights: [i32; 2],
}

/// The lines of a text, made into paragraphs.
#[derive(Default)]
struct Lines {
    look: Look,
    ruler: Arc<Ruler>,
    open: Option<Paragraph>,
    out: Vec<Paragraph>,
    /// The paragraph of each ruler and line. A ruler has that of what comes after it.
    numbers: Vec<usize>,
    /// How far down each paragraph starts, and how far down the last line ends.
    tops: Vec<i32>,
    down: i32,
}

impl Lines {
    fn end(mut self, budget: &mut Budget) -> Result<Vec<Paragraph>, Error> {
        self.close(budget)?;
        Ok(self.out)
    }

    fn close(&mut self, budget: &mut Budget) -> Result<(), Error> {
        if let Some(mut paragraph) = self.open.take() {
            budget.memory(size_of::<Paragraph>())?;
            paragraph.end = self.look.clone();
            self.out.push(paragraph);
        }
        Ok(())
    }
}

impl Reader<'_> {
    fn records(&mut self, data: &[u8], mut at: usize, lines: &mut Lines) -> Result<(), Error> {
        while let Some(head) = data.get(at..at + 6) {
            self.budget.work(1)?;
            let kind = head[0];
            let heights = [head[2], head[3]];
            let mut len = usize::from(u16::from_be_bytes([head[4], head[5]]));
            if self.version == Version::Three && kind == DRAWN {
                len = u32::from_be_bytes([head[2], head[3], head[4], head[5]]) as usize;
            }
            let rest = &data[at + 6..];
            let body = &rest[..len.min(rest.len())];
            self.parts.damaged += usize::from(body.len() < len);
            at += 6 + body.len();
            match kind {
                PICTURE => self.picture(body)?,
                SETTINGS => self.settings(body)?,
                // Some files have the list of what is drawn after the record and not in it.
                DRAWN if self.version == Version::Two && len <= COUNT[0] => {
                    self.parts.damaged += usize::from(body.len() < COUNT[0]);
                    let mut list = Bytes::new(rest.get(COUNT[0]..).unwrap_or(&[]));
                    self.drawn(&mut list)?;
                    at = data.len() - list.rest().len();
                }
                DRAWN => {
                    let count = COUNT[usize::from(self.version == Version::Three)];
                    self.drawn(&mut Bytes::new(body.get(count..).unwrap_or(&[])))?;
                }
                _ if kind & RULER != 0 => {
                    if let Some(ruler) = ruler(body) {
                        self.budget.memory(size_of::<Ruler>() + size_of_val(&ruler.tabs[..]))?;
                        lines.ruler = Arc::new(ruler);
                    } else {
                        self.parts.damaged += 1;
                    }
                    self.budget.memory(size_of::<usize>())?;
                    lines.numbers.push(lines.out.len());
                }
                // No line has these bits.
                _ if kind & 7 != 0 => self.parts.damaged += 1,
                _ => self.line(kind, heights, body, lines)?,
            }
        }
        self.parts.damaged += usize::from(at < data.len());
        Ok(())
    }

    /// Adds a line of text to its paragraph.
    fn line(&mut self, kind: u8, heights: [u8; 2], data: &[u8], lines: &mut Lines) -> Result<(), Error> {
        self.budget.work(data.len())?;
        self.budget.memory(2 * size_of::<usize>())?;
        lines.numbers.push(lines.out.len());
        let is_first = lines.open.is_none();
        let mut paragraph = lines.open.take().unwrap_or_else(|| {
            lines.tops.push(lines.down);
            Paragraph { ruler: lines.ruler.clone(), ..Paragraph::default() }
        });
        if heights[0] & NEW_PAGE != 0 {
            if is_first {
                paragraph.new_page = !lines.out.is_empty();
            } else {
                paragraph.push(&lines.look, Content::PageBreak, self.budget)?;
            }
        }
        // A file that was not laid out has no heights.
        lines.down = lines.down.saturating_add(if heights[1] == 0 { 12 } else { heights[1].into() });
        let is_three = self.version == Version::Three;
        let (code, code_len) = if self.version == Version::One { (1, 5) } else { (2, 6) };
        let (mut at, mut from) = (0, 0);
        while let Some(&byte) = data.get(at) {
            // Every special sign ends the text before it.
            let (len, content) = match byte {
                _ if byte == code => {
                    paragraph.text(&lines.look, &data[from..at], self.budget)?;
                    match data.get(at + 1..at + code_len) {
                        Some(look) => lines.look = look_of(look),
                        None => self.parts.damaged += 1,
                    }
                    at = (at + code_len).min(data.len());
                    from = at;
                    continue;
                }
                // Some files have a line whose first look has lost its code.
                0 if at == 0 && is_three && data.get(4) == Some(&0xff) => {
                    lines.look = look_of(&data[..4]);
                    at = 5;
                    from = at;
                    continue;
                }
                // The ends of what was selected when the file was saved.
                0x10 | 0x11 => (1, None),
                // What Works fills in itself has two bytes after it. Signs of a font can have the same codes.
                0x14..=0x17 if is_three && data.get(at + 1).is_some_and(|&next| next < 0x20) => {
                    let content = match byte {
                        0x14 => Content::Note,
                        0x16 => Content::Time,
                        0x17 => Content::Date,
                        _ => Content::Other(byte.into()),
                    };
                    (3, Some(content))
                }
                5 | 6 if let Some((len, content)) = merge(&data[at..], self.version) => {
                    self.budget.memory(len)?;
                    (len, Some(content))
                }
                0x18 if is_three => (1, Some(Content::PageNumber)),
                0x19 if is_three => (1, Some(Content::Title)),
                _ => {
                    at += 1;
                    continue;
                }
            };
            paragraph.text(&lines.look, &data[from..at], self.budget)?;
            if let Some(content) = content {
                paragraph.push(&lines.look, content, self.budget)?;
            }
            at = (at + len).min(data.len());
            from = at;
        }
        paragraph.text(&lines.look, &data[from..], self.budget)?;
        lines.open = Some(paragraph);
        if kind & ENDS != 0 {
            lines.close(self.budget)?;
        }
        Ok(())
    }

    /// The print record, the margins, and in versions 1 and 2 the header, the footer and how text looks that does not say it.
    fn settings(&mut self, data: &[u8]) -> Result<(), Error> {
        let Some(page) = page(data) else {
            self.parts.damaged += 1;
            return Ok(());
        };
        self.parts.page = page;
        if self.version == Version::Three {
            return Ok(());
        }
        let look = look_of(&[330, 331, 333, 335].map(|at| data.get(at).copied().unwrap_or(0)));
        let width = (page.width - page.margins.left - page.margins.right).in_units(Unit::POINT);
        for (band, at) in [130, 230].into_iter().enumerate() {
            let text = data.get(at + 1..at + 100).unwrap_or(&[]);
            let len = usize::from(data.get(at).copied().unwrap_or(0));
            // No text has more than fits.
            let text = text.get(..len).unwrap_or(&[]);
            if !text.is_empty() {
                let paragraphs = vec![coded(text, &look, width.clamp(0, 0x3fff) as u16, self.budget)?];
                self.heights[band] = i32::from(look.size) * 5 / 4;
                let story = Some(Story { paragraphs, placed: Vec::new() });
                *[&mut self.parts.header, &mut self.parts.footer][band] = story;
            }
        }
        Ok(())
    }

    /// A picture of version 1 or 2: the line that it is beside, how far it is from that, and the picture.
    fn picture(&mut self, data: &[u8]) -> Result<(), Error> {
        let mut bytes = Bytes::new(data);
        let mut head = || {
            bytes.long()?;
            let line = bytes.word()?;
            bytes.word()?;
            Some((line, [bytes.signed()?, bytes.signed()?, bytes.signed()?, bytes.signed()?].map(i32::from)))
        };
        let Some((line, [top, left, bottom, right])) = head() else {
            self.parts.damaged += 1;
            return Ok(());
        };
        let picture = bytes.rest();
        self.budget.memory(size_of::<Placed>() + picture.len())?;
        let size = [right - left, bottom - top];
        let thing = Thing::Picture(Arc::from(picture));
        self.pictures.push((line.into(), Placed { beside: 0, left, size, thing }));
        Ok(())
    }

    /// The list of what is drawn, from its count on.
    fn drawn(&mut self, bytes: &mut Bytes<'_>) -> Result<(), Error> {
        let Some(count) = bytes.word() else {
            self.parts.damaged += 1;
            return Ok(());
        };
        let is_old = self.version == Version::Two;
        let is_whole = drawn::list(bytes, count, is_old, 1, &mut self.drawn, self.budget)?;
        self.parts.damaged += usize::from(!is_whole);
        Ok(())
    }

    /// Finds the paragraphs that pictures and the like are beside.
    fn place(&mut self, mut lines: Lines) -> Result<(), Error> {
        lines.close(self.budget)?;
        let last = lines.out.len().saturating_sub(1);
        let mut placed: Vec<([i32; 2], Placed)> = Vec::new();
        for (line, mut picture) in std::mem::take(&mut self.pictures) {
            picture.beside = lines.numbers.get(line).copied().unwrap_or(last).min(last);
            placed.push(([line as i32, picture.left], picture));
        }
        for Drawn { top, left, size, what, .. } in std::mem::take(&mut self.drawn) {
            let What::Thing(thing) = what else {
                self.parts.damaged += 1;
                continue;
            };
            let beside = lines.tops.partition_point(|&start| start <= top).saturating_sub(1);
            placed.push(([top, left], Placed { beside, left, size, thing }));
        }
        self.budget.memory(placed.len() * size_of::<Placed>())?;
        self.budget.work(placed.len().saturating_mul(16))?;
        placed.sort_by_key(|(place, placed)| (placed.beside, *place));
        let placed = placed.into_iter().map(|(_, placed)| placed).collect();
        self.parts.main = Story { paragraphs: lines.out, placed };
        Ok(())
    }
}

/// The font in two bytes, the size and the style. Versions 2 and 3 have one more byte, always the same.
fn look_of(data: &[u8]) -> Look {
    let byte = |at: usize| data.get(at).copied().unwrap_or(0);
    let size = if byte(2) == 0 { 12 } else { byte(2).into() };
    let font = Font { number: u16::from_be_bytes([byte(0), byte(1)]), name: None };
    Look { font, size, style: u16::from(byte(3) & 0x7f), ..Look::default() }
}

/// How the lines after it stand. A ruler that says no more than its alignment has only that.
fn ruler(data: &[u8]) -> Option<Ruler> {
    let alignment = match data.first()? {
        b'C' => Alignment::Center,
        b'R' => Alignment::Right,
        b'F' => Alignment::Justify,
        _ => Alignment::Left,
    };
    let number = |at: usize| signed(data, at).unwrap_or(0);
    let [edge, left, first] = [10, 12, 14].map(number);
    Some(Ruler {
        alignment,
        spacing: data.get(1).map_or(1, |&n| n.clamp(1, 3)) + 1,
        left,
        first,
        right: if edge > left { Right::FromLeft(edge) } else { Right::default() },
        tabs: data
            .get(16..)
            .unwrap_or(&[])
            .as_chunks::<2>()
            .0
            .iter()
            .map(|&stop| tab(u16::from_be_bytes(stop)))
            .collect(),
    })
}

/// Where the form letter gets a name or the like: that of the database and that of the field in it, each in a room of its own.
/// Also how long it is with its code. Version 2 has a byte after each name with anything in it.
fn merge(data: &[u8], version: Version) -> Option<(usize, Content)> {
    let (room, len) = match (version, data.first()?) {
        (Version::Two, 5) => (32, 67),
        (Version::Three, 6) => (64, 97),
        _ => return None,
    };
    let data = data.get(..len)?;
    let name = |at: usize, room: usize| {
        let (&len, name) = data[at..at + room].split_first()?;
        let (name, rest) = name.split_at_checked(len.into())?;
        (len > 0 && rest.iter().all(|&byte| byte == 0)).then(|| name.to_vec())
    };
    let database = name(1, 32)?;
    let field = name(if room == 32 { 34 } else { 33 }, room)?;
    Some((len, Content::Merge { database, field }))
}

/// The paper of a print record, and the margins after it: at the left, the top, the right and the bottom, in 120ths of an inch.
fn page(data: &[u8]) -> Option<Page> {
    let (width, height) = paper(data.get(..print_record::LENGTH)?)?;
    let margin =
        |at: usize| Some(Length::new(word(data, print_record::LENGTH + at)?.into(), Unit::per_inch(120)));
    let margins = Sides { left: margin(0)?, top: margin(2)?, right: margin(4)?, bottom: margin(6)? };
    let least = Length::points(LEAST);
    let is_sane =
        margins.left + margins.right + least <= width && margins.top + margins.bottom + least <= height;
    let margins = if is_sane { margins } else { Page::default().margins };
    Some(Page { width, height, margins, ..Page::default() })
}

/// How wide and how high the paper of a print record is.
pub(crate) fn paper(record: &[u8]) -> Option<(Length, Length)> {
    let number = |at: usize| signed(record, at).map(i64::from);
    let dots = |at: usize| number(at).filter(|n| (36..=1200).contains(n)).unwrap_or(72);
    let [top, left, bottom, right] = [16, 18, 20, 22].map(|at| number(at).unwrap_or(0));
    // From an inch to seventy.
    let long = |n: i64, dots: i64| {
        (dots..=70 * dots).contains(&n).then(|| Length::new(n, Unit::per_inch(dots as u32)))
    };
    Some((long(right - left, dots(6))?, long(bottom - top, dots(4))?))
}

/// A header or a footer of version 1 or 2: one line with codes in it, each a letter after `&`.
fn coded(text: &[u8], plain: &Look, width: u16, budget: &mut Budget) -> Result<Paragraph, Error> {
    budget.work(text.len())?;
    // What stands at the left, in the middle and at the right.
    let mut parts: [Vec<(Look, Result<u8, Content>)>; 3] = Default::default();
    let (mut part, mut look, mut at) = (0, plain.clone(), 0);
    while let Some(&byte) = text.get(at) {
        let code = text.get(at + 1).filter(|_| byte == b'&').map(u8::to_ascii_lowercase);
        at += if code.is_some() { 2 } else { 1 };
        match code {
            Some(b'l') => part = 0,
            Some(b'c') => part = 1,
            Some(b'r') => part = 2,
            Some(b'b') => look.style ^= 1,
            Some(b'i') => look.style ^= 2,
            Some(b'p') => parts[part].push((look.clone(), Err(Content::PageNumber))),
            Some(b'd') => parts[part].push((look.clone(), Err(Content::Date))),
            Some(b't') => parts[part].push((look.clone(), Err(Content::Time))),
            Some(b'f') => parts[part].push((look.clone(), Err(Content::Title))),
            // No code that is known: as it stands.
            Some(_) => {
                at -= 1;
                parts[part].push((look.clone(), Ok(b'&')));
            }
            None => parts[part].push((look.clone(), Ok(byte))),
        }
    }
    let mut ruler = Ruler { spacing: 2, ..Ruler::default() };
    let mut paragraph = Paragraph { end: plain.clone(), ..Paragraph::default() };
    match parts.each_ref().map(|part| part.is_empty()) {
        [true, false, true] => ruler.alignment = Alignment::Center,
        [true, true, false] => ruler.alignment = Alignment::Right,
        [_, true, true] => {}
        _ => {
            ruler.tabs =
                vec![Tab { at: width / 2, kind: TabKind::Center }, Tab { at: width, kind: TabKind::Right }];
        }
    }
    let has_tabs = !ruler.tabs.is_empty();
    paragraph.ruler = Arc::new(ruler);
    let last = parts.iter().rposition(|part| !part.is_empty()).unwrap_or(0);
    for (number, part) in parts.into_iter().enumerate() {
        if has_tabs && (1..=last).contains(&number) {
            paragraph.text(plain, b"\t", budget)?;
        }
        for (look, sign) in part {
            match sign {
                Ok(byte) => paragraph.text(&look, &[byte], budget)?,
                Err(content) => paragraph.push(&look, content, budget)?,
            }
        }
    }
    Ok(paragraph)
}
