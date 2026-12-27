//! The parts of a MacWrite file.
//!
//! A file has three windows, the main text, the header and the footer. Each is a row of items: a ruler that holds for what
//! comes after it, a text, or a picture. Nothing here fails on a damaged item: it is left out, or is as long as the
//! file goes.

use std::borrow::Cow;

use docmeleon_core::{Budget, Error, Limits, What};

/// The fifteen letters that packed text has in half a byte, most used first. A file's own are in its resource fork (`STR `
/// 700); these are those of English MacWrite.
pub const LETTERS: [u8; 15] = *b" etnroaisdlhcfp";

/// How long the parts at the start are.
const GLOBALS: usize = 40;
const RECORD: usize = 120;
const WINDOW: usize = 46;
/// Where the items can start, and how long the entry of one is.
const ITEMS: usize = GLOBALS + RECORD + 3 * WINDOW;
const ENTRY: usize = 16;
/// The same in version 3, whose entries come before the items.
const OLD_GLOBALS: usize = 20;
const OLD_WINDOW: usize = 34;
const OLD_ENTRIES: usize = OLD_GLOBALS + RECORD + 3 * OLD_WINDOW;

/// How high a ruler is in a window.
const RULER_HEIGHT: i16 = 48;

/// Bits of a text's status byte: its alignment, whether it is packed, and whether the alignment is its own and not its
/// ruler's.
const JUSTIFICATION: u8 = 0x03;
const PACKED: u8 = 0x08;
const OWN: u8 = 0x40;

/// A bit of a look's style.
pub(crate) const STYLE_BOLD: u8 = 1;

/// What a page break has where a picture has its frame.
const MAGIC: &[u8; 8] = b"MAGICPIC";

fn word(data: &[u8], at: usize) -> Option<u16> {
    data.get(at..at.checked_add(2)?).map(|b| u16::from_be_bytes([b[0], b[1]]))
}

fn signed(data: &[u8], at: usize) -> Option<i16> {
    word(data, at).map(|n| n as i16)
}

fn long(data: &[u8], at: usize) -> Option<usize> {
    data.get(at..at.checked_add(4)?).map(|b| u32::from_be_bytes([b[0], b[1], b[2], b[3]]) as usize)
}

/// Which programs a file is of.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Version {
    /// MacWrite 2.2 and older: 3 in the file.
    Old,
    /// MacWrite 4.5 and later: 6 in the file.
    New,
}

/// A MacWrite file, taken apart as far as its [`Version`]; [`File::parts`] goes on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct File<'a> {
    data: Cow<'a, [u8]>,
    version: Version,
    letters: [u8; 15],
}

/// What is in a file.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Parts<'a> {
    /// The main text.
    pub main: Window<'a>,
    /// The header.
    pub header: Window<'a>,
    /// The footer.
    pub footer: Window<'a>,
    /// Whether the document has its header. MacWrite keeps the text of one that was taken out.
    pub has_header: bool,
    /// Whether it has its footer.
    pub has_footer: bool,
    /// The first page has no header and footer.
    pub title_page: bool,
    /// The number of the first page.
    pub first_page: i16,
    /// The Print Manager's print record, of 120 bytes.
    pub record: Cow<'a, [u8]>,
    /// How many items were left out, or were not whole.
    pub damaged: usize,
}

/// One of the three texts.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Window<'a> {
    /// What is in it.
    pub items: Vec<Item<'a>>,
    /// Where the page number, the date and the time stand.
    pub icons: Icons,
}

/// The places of what MacWrite fills in itself, once in each window; `None` where it was not put.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Icons {
    /// The page's number.
    pub page: Option<Place>,
    /// Today's date.
    pub date: Option<Place>,
    /// The time.
    pub time: Option<Place>,
}

/// A place in a window, in dots of the printer.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Place {
    /// From the window's top, without the heights of rulers.
    pub down: i16,
    /// From an inch right of the paper's left edge.
    pub across: i16,
}

/// An item of a window.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Item<'a> {
    /// How high it is, in dots. 0 where the file does not say.
    pub height: u16,
    /// How far down it starts, in the window or on its page.
    pub top: i16,
    /// The page that it is on. 0 where the file does not say.
    pub page: u8,
    /// What it is.
    pub content: Content<'a>,
}

/// What an item is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Content<'a> {
    /// Holds for what comes after it.
    Ruler(Ruler),
    /// A paragraph.
    Text(Text),
    /// A picture.
    Picture(Picture<'a>),
    /// What comes next starts on a new page.
    PageBreak,
}

/// How lines of text stand between the margins.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Alignment {
    /// At the left margin.
    #[default]
    Left,
    /// In the middle.
    Center,
    /// At the right margin.
    Right,
    /// From margin to margin.
    Justify,
}

/// A ruler. Its places are in dots of the printer, from an inch right of the paper's left edge.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Ruler {
    /// Where lines start.
    pub left: i16,
    /// Where the first line of a paragraph starts.
    pub first: i16,
    /// Where lines end.
    pub right: i16,
    /// How they stand between those.
    pub alignment: Alignment,
    /// How many half lines there are between two lines.
    pub spacing: u16,
    /// Lines are a sixth of an inch high, whatever their text.
    pub six_lines: bool,
    /// Ten at most. Those of decimal tabs are negative.
    pub tabs: Vec<i16>,
}

/// A paragraph.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Text {
    /// Its characters in Mac OS Roman, with the carriage return that ends it. The last one of a window has none.
    pub text: Vec<u8>,
    /// How they look, each from where it says on.
    pub looks: Vec<Look>,
    /// Its alignment, if that is not its ruler's.
    pub alignment: Option<Alignment>,
    /// The heights of its lines, in dots: each a byte, and one of 0x80 and a number after it if so many lines have it. None in
    /// version 3.
    pub lines: Vec<u8>,
}

/// How characters look.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Look {
    /// The first character that has it.
    pub from: u16,
    /// In points.
    pub size: u8,
    /// 1 bold, 2 italic, 4 underline, 8 outline, 16 shadow, 32 superscript, 64 subscript.
    pub style: u8,
    /// The font's number.
    pub font: u16,
}

/// A picture.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Picture<'a> {
    /// Its top, left, bottom and right, in dots: its place across, and its size.
    pub frame: [i16; 4],
    /// The QuickDraw picture, without the 512 bytes that a file of its own would have before it.
    pub data: Cow<'a, [u8]>,
}

/// Whether these bytes may be a MacWrite document. There is no signature: a version number, and then the numbers of items, of
/// which each window has one or more, and where those of the main text are.
pub fn is_macwrite(data: &[u8]) -> bool {
    version(data).is_some()
}

fn version(data: &[u8]) -> Option<Version> {
    let count = |at: usize| usize::from(word(data, at).unwrap_or(0));
    match word(data, 0)? {
        6 => {
            let first = long(data, 252 + 12).filter(|&at| at >= ITEMS)?;
            let entry = data.get(first..first.checked_add(ENTRY)?)?;
            let has_items = [2, 4, 6].into_iter().all(|at| count(at) > 0);
            (has_items && (ITEMS..=data.len()).contains(&place(entry))).then_some(Version::New)
        }
        3 => {
            let counts = [4, 6, 8].map(count);
            let is_old = counts.iter().all(|&n| n > 0)
                && OLD_ENTRIES + 8 * counts.iter().sum::<usize>() <= count(2)
                && word(data, count(2)).is_some_and(|kind| kind <= 2);
            is_old.then_some(Version::Old)
        }
        _ => None,
    }
}

/// Where an entry's item is.
fn place(entry: &[u8]) -> usize {
    u32::from_be_bytes([0, entry[9], entry[10], entry[11]]) as usize
}

impl<'a> File<'a> {
    /// Takes the bytes of a data fork for a MacWrite file.
    pub fn parse(data: &'a [u8]) -> Result<File<'a>, Error> {
        let version = version(data).ok_or(Error::NotThisFormat)?;
        Ok(File { data: Cow::Borrowed(data), version, letters: LETTERS })
    }

    /// The same file, whose packed text has these letters instead of [`LETTERS`]: those of `STR ` 700 in its resource fork.
    pub fn with_letters(self, letters: [u8; 15]) -> File<'a> {
        File { letters, ..self }
    }

    /// The bytes of the file.
    pub fn to_bytes(&self) -> Vec<u8> {
        self.data.to_vec()
    }

    /// Which programs it is of.
    pub fn version(&self) -> Version {
        self.version
    }

    /// What is in it.
    pub fn parts(&self, limits: &Limits) -> Result<Parts<'_>, Error> {
        self.parts_within(&mut Budget::new(limits))
    }

    pub(crate) fn parts_within(&self, budget: &mut Budget) -> Result<Parts<'_>, Error> {
        match self.version {
            Version::New => new_parts(&self.data, &self.letters, budget),
            Version::Old => old_parts(&self.data, budget),
        }
    }

    /// Makes a file of version 6 of these parts.
    pub fn from_parts(parts: &Parts<'_>) -> Result<File<'static>, Error> {
        let too_many = Error::DoesNotFit(What::ParagraphFormat);
        let mut out = vec![0; ITEMS];
        let mut put = |at: usize, bytes: &[u8]| out[at..at + bytes.len()].copy_from_slice(bytes);
        put(0, &6u16.to_be_bytes());
        for (at, window) in [(2, &parts.main), (4, &parts.header), (6, &parts.footer)] {
            let count = u16::try_from(window.items.len()).ok().filter(|&n| usize::from(n) <= MOST_ITEMS);
            put(at, &count.ok_or(too_many)?.to_be_bytes());
        }
        for (at, on) in [(8, parts.title_page), (11, parts.has_footer), (12, parts.has_header)] {
            put(at, &[if on { 0xff } else { 0 }]);
        }
        put(16, &parts.first_page.to_be_bytes());
        put(GLOBALS, parts.record.get(..RECORD).unwrap_or(&[0; RECORD]));
        for (number, window) in [&parts.footer, &parts.header, &parts.main].into_iter().enumerate() {
            let variables = put_window(window, &mut out)?;
            let at = GLOBALS + RECORD + number * WINDOW;
            out[at..at + WINDOW].copy_from_slice(&variables);
        }
        // The places that are free: none before the file's end, which every document names.
        let at = u32::try_from(out.len()).map_err(|_| Error::DoesNotFit(What::ParagraphFormat))?;
        out[18..26].copy_from_slice(&[&at.to_be_bytes()[..], &[0, 8, 0, 8]].concat());
        out.extend([at + 8, 0].map(u32::to_be_bytes).concat());
        Ok(File { data: Cow::Owned(out), version: Version::New, letters: LETTERS })
    }
}

/// How many items a window can have: the length of their list is a word.
pub(crate) const MOST_ITEMS: usize = u16::MAX as usize / ENTRY;

/// Writes a window's items at the end of the file, and gives its variables.
fn put_window(window: &Window<'_>, out: &mut Vec<u8>) -> Result<Vec<u8>, Error> {
    let (mut entries, mut heights) = (Vec::new(), Vec::new());
    for item in &window.items {
        // Places have three bytes, and lengths two.
        let at = u32::try_from(out.len()).ok().filter(|at| at >> 24 == 0);
        let at = at.ok_or(Error::DoesNotFit(What::Unknown))?.to_be_bytes();
        let (content, status, what) = match &item.content {
            Content::Ruler(ruler) => (put_ruler(ruler), 0, What::ParagraphFormat),
            Content::Text(text) => {
                let own = text.alignment.map_or(0, |alignment| OWN | code(alignment));
                (put_text(text).ok_or(Error::DoesNotFit(What::ParagraphFormat))?, own, What::ParagraphFormat)
            }
            Content::Picture(picture) => {
                let frame = picture.frame.map(i16::to_be_bytes);
                ([&frame.concat(), &picture.data[..]].concat(), 0, What::Picture)
            }
            Content::PageBreak => ([&[0; 10], &MAGIC[..]].concat(), 0, What::ParagraphFormat),
        };
        // The height tells a ruler, a text and a picture from each other.
        let height = item.height.clamp(1, i16::MAX as u16) as i16;
        let height = match item.content {
            Content::Ruler(_) => 0,
            Content::Text(_) => height,
            Content::Picture(_) | Content::PageBreak => -height,
        };
        entries.extend([height, item.top].map(i16::to_be_bytes).concat());
        entries.extend([item.page, 0, 0, 0, status, at[1], at[2], at[3]]);
        entries.extend(u16::try_from(content.len()).map_err(|_| Error::DoesNotFit(what))?.to_be_bytes());
        entries.extend([0, 0]);
        let lines = if let Content::Text(text) = &item.content { &text.lines[..] } else { &[] };
        let count = u16::try_from(lines.len()).map_err(|_| Error::DoesNotFit(What::ParagraphFormat))?;
        heights.extend(count.to_be_bytes());
        heights.extend(lines);
        heights.resize(heights.len().next_multiple_of(2), 0);
        out.extend(content);
        out.resize(out.len().next_multiple_of(2), 0);
    }
    // An insertion point at the start, and a window that shows it.
    let mut variables = vec![0, 1, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0];
    for list in [entries, heights] {
        let too_long = |_| Error::DoesNotFit(What::ParagraphFormat);
        variables.extend(u32::try_from(out.len()).map_err(too_long)?.to_be_bytes());
        variables.extend(u16::try_from(list.len()).map_err(too_long)?.to_be_bytes());
        out.extend(list);
    }
    let Icons { page, date, time } = window.icons;
    for (icon, across) in [(page, 30), (date, 236), (time, 442)] {
        // One that was not put there is above the window's top.
        let place = icon.unwrap_or(Place { down: -14, across });
        variables.extend([place.down, place.across].map(i16::to_be_bytes).concat());
    }
    // The heights of rulers count in the places of icons, and typing starts in Geneva 12.
    variables.extend([0, 0, 0, 0, 0xff, 0xff, 12, 0, 0, 3]);
    Ok(variables)
}

fn put_ruler(ruler: &Ruler) -> Vec<u8> {
    let count = ruler.tabs.len().min(10);
    let mut out = [ruler.left, ruler.right].map(i16::to_be_bytes).concat();
    out.extend([code(ruler.alignment), count as u8]);
    out.extend((ruler.spacing & 0x7fff | if ruler.six_lines { 0x8000 } else { 0 }).to_be_bytes());
    out.extend(ruler.first.to_be_bytes());
    out.extend(ruler.tabs[..count].iter().flat_map(|tab| tab.to_be_bytes()));
    out.resize(34, 0);
    out
}

/// `None` if it is longer than an item can be.
fn put_text(text: &Text) -> Option<Vec<u8>> {
    let mut out = u16::try_from(text.text.len()).ok()?.to_be_bytes().to_vec();
    out.extend(&text.text);
    out.resize(out.len().next_multiple_of(2), 0);
    out.extend(u16::try_from(6 * text.looks.len()).ok()?.to_be_bytes());
    for look in &text.looks {
        out.extend(look.from.to_be_bytes());
        out.extend([look.size, look.style]);
        out.extend(look.font.to_be_bytes());
    }
    Some(out)
}

/// Where the icons stand that a window's variables have at `at`. `without` is 0 where the height of the ruler above them counts in
/// that: so it is in the documents found, 48 dots further down.
fn icons(data: &[u8], at: usize, without: Option<&u8>) -> Icons {
    let [page, date, time] = [0, 4, 8].map(|k| {
        let [down, across] = [0, 2].map(|i| signed(data, at + k + i).unwrap_or(-1));
        let down = if without == Some(&0) && down >= RULER_HEIGHT { down - RULER_HEIGHT } else { down };
        (down >= 0).then_some(Place { down, across })
    });
    Icons { page, date, time }
}

fn new_parts<'d>(data: &'d [u8], letters: &[u8; 15], budget: &mut Budget) -> Result<Parts<'d>, Error> {
    let mut damaged = 0;
    // Items do not overlap: together they are no longer than the file.
    let mut left = data.len();
    let mut window = |count: usize, at: usize| -> Result<Window<'d>, Error> {
        let list = long(data, at + 12).filter(|&list| list >= ITEMS).unwrap_or(data.len());
        let count = usize::from(word(data, count).unwrap_or(0));
        let entries = data.get(list..).unwrap_or(&[]).as_chunks::<ENTRY>().0;
        damaged += count.saturating_sub(entries.len());
        let mut items = Vec::new();
        let heights = long(data, at + 18).filter(|&at| at >= ITEMS);
        let mut heights = heights.and_then(|at| data.get(at..)).unwrap_or(&[]);
        for entry in &entries[..count.min(entries.len())] {
            let len = word(heights, 0).map_or(0, usize::from);
            let lines = heights.get(2..2 + len).unwrap_or(&[]);
            heights = heights.get(2 + len.next_multiple_of(2)..).unwrap_or(&[]);
            let height = i16::from_be_bytes([entry[0], entry[1]]);
            let top = i16::from_be_bytes([entry[2], entry[3]]);
            let len = usize::from(u16::from_be_bytes([entry[12], entry[13]]));
            let rest = data.get(place(entry)..).unwrap_or(&[]);
            let body = &rest[..len.min(rest.len()).min(left)];
            left -= body.len();
            // Unpacked, a text has up to twice as many letters.
            budget.memory(2 * body.len() + lines.len() + size_of::<Item<'_>>())?;
            let content = match height {
                0 => ruler(body).map(Content::Ruler),
                1.. => text(body, entry[8], letters, lines).map(Content::Text),
                _ => picture(body),
            };
            damaged += usize::from(content.is_none() || body.len() < len);
            let (height, page) = (height.unsigned_abs(), entry[4]);
            items.extend(content.map(|content| Item { height, top, page, content }));
        }
        Ok(Window { items, icons: icons(data, at + 24, data.get(at + 41)) })
    };
    let (main, header, footer) = (window(2, 252)?, window(4, 206)?, window(6, 160)?);
    let on = |at: usize| data.get(at).is_some_and(|&b| b != 0);
    Ok(Parts {
        main,
        header,
        footer,
        has_header: on(12),
        has_footer: on(11),
        title_page: on(8),
        first_page: signed(data, 16).unwrap_or(1),
        record: Cow::Borrowed(data.get(GLOBALS..GLOBALS + RECORD).unwrap_or(&[])),
        damaged,
    })
}

fn old_parts<'d>(data: &'d [u8], budget: &mut Budget) -> Result<Parts<'d>, Error> {
    let mut damaged = 0;
    let mut at = usize::from(word(data, 2).unwrap_or(0));
    let mut entry = OLD_ENTRIES;
    let mut window = |count: usize, number: usize| -> Result<Window<'d>, Error> {
        let count = usize::from(word(data, count).unwrap_or(0));
        let mut items = Vec::new();
        for k in 0..count {
            let (Some(kind @ 0..=2), Some(len)) = (word(data, at), word(data, at + 2)) else {
                // What follows cannot be told from anything.
                damaged += count - k;
                break;
            };
            let [height, top] = [0, 2].map(|i| signed(data, entry + i).unwrap_or(0));
            let rest = &data[at + 4..];
            let body = &rest[..usize::from(len).min(rest.len())];
            entry += 8;
            at += 4 + body.len();
            budget.memory(body.len() + size_of::<Item<'_>>())?;
            let content = match kind {
                0 => ruler(body).map(Content::Ruler),
                1 => text(body, 0, &LETTERS, &[]).map(Content::Text),
                _ => picture(body),
            };
            damaged += usize::from(content.is_none() || body.len() < usize::from(len));
            let height = height.unsigned_abs();
            items.extend(content.map(|content| Item { height, top, page: 0, content }));
        }
        let place = OLD_GLOBALS + RECORD + number * OLD_WINDOW;
        Ok(Window { items, icons: icons(data, place + 12, None) })
    };
    let (main, header, footer) = (window(4, 0)?, window(6, 1)?, window(8, 2)?);
    let on = |at: usize| data.get(at).is_some_and(|&b| b != 0);
    Ok(Parts {
        main,
        header,
        footer,
        has_header: on(14),
        has_footer: on(13),
        title_page: on(10),
        first_page: signed(data, 18).unwrap_or(1),
        record: Cow::Borrowed(data.get(OLD_GLOBALS..OLD_GLOBALS + RECORD).unwrap_or(&[])),
        damaged,
    })
}

fn alignment(code: u8) -> Option<Alignment> {
    use Alignment::*;
    [Left, Center, Right, Justify].get(usize::from(code)).copied()
}

fn code(alignment: Alignment) -> u8 {
    alignment as u8
}

fn ruler(body: &[u8]) -> Option<Ruler> {
    let spacing = word(body, 6)?;
    let count = usize::from(body[5]).min(10);
    Some(Ruler {
        left: signed(body, 0)?,
        right: signed(body, 2)?,
        alignment: alignment(body[4]).unwrap_or_default(),
        spacing: spacing & 0x7fff,
        six_lines: spacing & 0x8000 != 0,
        first: signed(body, 8)?,
        tabs: (0..count).map_while(|k| signed(body, 10 + 2 * k)).collect(),
    })
}

fn text(body: &[u8], status: u8, letters: &[u8; 15], lines: &[u8]) -> Option<Text> {
    let count = usize::from(word(body, 0)?);
    let body = &body[2..];
    let (text, used) = match status & PACKED {
        0 => (body[..count.min(body.len())].to_vec(), count),
        _ => unpack(body, count, letters),
    };
    let after = used.next_multiple_of(2);
    let len = usize::from(word(body, after).unwrap_or(0));
    let looks = body.get(after + 2..).map_or(&[][..], |rest| &rest[..len.min(rest.len())]);
    let look = |b: &[u8; 6]| Look {
        from: u16::from_be_bytes([b[0], b[1]]),
        size: b[2],
        style: b[3],
        font: u16::from_be_bytes([b[4], b[5]]),
    };
    let own = (status & OWN != 0).then(|| alignment(status & JUSTIFICATION)).flatten();
    let looks = looks.as_chunks::<6>().0.iter().map(look).collect();
    Some(Text { text, looks, alignment: own, lines: lines.to_vec() })
}

/// Packed text: a letter of `letters` in half a byte, or 15 and then a byte. Gives also how many bytes it takes.
fn unpack(packed: &[u8], count: usize, letters: &[u8; 15]) -> (Vec<u8>, usize) {
    let half = |at: usize| packed.get(at / 2).map(|b| if at.is_multiple_of(2) { b >> 4 } else { b & 15 });
    let mut text = Vec::with_capacity(count.min(2 * packed.len()));
    let mut at = 0;
    while text.len() < count {
        let Some(n) = half(at) else { break };
        at += 1;
        text.push(match letters.get(usize::from(n)) {
            Some(&letter) => letter,
            None => {
                let (Some(high), Some(low)) = (half(at), half(at + 1)) else { break };
                at += 2;
                high << 4 | low
            }
        });
    }
    (text, at.div_ceil(2))
}

fn picture(body: &[u8]) -> Option<Content<'_>> {
    if body.get(10..18) == Some(MAGIC) {
        return Some(Content::PageBreak);
    }
    let frame = [signed(body, 0)?, signed(body, 2)?, signed(body, 4)?, signed(body, 6)?];
    Some(Content::Picture(Picture { frame, data: Cow::Borrowed(&body[8..]) }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn packed_text() {
        // "the" and a capital, which takes a byte of its own.
        assert_eq!(unpack(&[0x2b, 0x1f, 0x41, 0x00], 5, &LETTERS), (b"theA ".to_vec(), 4));
        assert_eq!(unpack(&[0x2b, 0xf4], 9, &LETTERS).0, b"th");
    }
}
