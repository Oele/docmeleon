//! The parts of a MacWrite II file.
//!
//! A file is a row of blocks of 256 bytes, counted from 1. All but the text itself stands in chains of blocks: the last two bytes of each name the
//! next one. The chain from block 3 on has the tables that hold for the whole document, and then its pages with their frames;
//! a frame names the block where the chain of its text begins. Nothing here fails on damage: a table ends where the file does.

use docmeleon_core::{Budget, Error, Length, Limits, Unit};
use docmeleon_packing::charset::mac_roman_text;
use docmeleon_packing::print_record;

/// How long a block is, and how much of it a chain has.
const BLOCK: usize = 256;
const LINK: usize = 2;
/// How each file starts.
const MAGIC: [u8; 4] = [0, 0x2e, 0, 0x2e];
/// The block with the tables of the document.
const TABLES: i16 = 3;

/// Where in the first block things are.
const RECORD: usize = 4;
const FLAGS: usize = 0x7e;
const PAGES: usize = 0x94;
const HEIGHT: usize = 0x96;
const WIDTH: usize = 0x9a;
const MARGINS: usize = 0x9e;
const COLUMNS: usize = 0xae;
const GAP: usize = 0xb0;
const FIRST_PAGE: usize = 0xca;

/// A flag: the first page has no header and footer.
const TITLE_PAGE: u16 = 0x0400;

/// How long the entries of tables are.
const STYLE: usize = 42;
const LOOK: usize = 10;
const RULER: usize = 202;
const TABS: usize = 42;
const TAB: usize = 8;
const RUN: usize = 6;
const PIECE: usize = 4;
const SIGN: usize = 8;
const PICTURE: usize = 62;

/// The signs that a frame's list starts, goes on and ends with, and the two kinds of frames: with text, and the place on a page for the main text.
const MORE: [u8; 2] = [0, 1];
const END: u8 = 2;
const WITH_TEXT: u8 = 3;
const MAIN_PLACE: u8 = 0xfd;

/// The character that a picture stands for.
pub(crate) const PICTURE_SIGN: u8 = 4;

pub(crate) fn word(data: &[u8], at: usize) -> Option<u16> {
    data.get(at..at.checked_add(2)?).map(|b| u16::from_be_bytes([b[0], b[1]]))
}

fn long(data: &[u8], at: usize) -> Option<u32> {
    data.get(at..at.checked_add(4)?).map(|b| u32::from_be_bytes([b[0], b[1], b[2], b[3]]))
}

/// A length in points, with 16 bits behind the point.
fn length(data: &[u8], at: usize) -> Length {
    Length::new(i64::from(long(data, at).unwrap_or(0) as i32), Unit::per_inch(72 << 16))
}

/// A MacWrite II file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct File<'a> {
    data: &'a [u8],
}

/// What holds for the whole of a file, and its pages.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Parts {
    /// The Print Manager's print record, of 120 bytes.
    pub record: Vec<u8>,
    /// How wide the paper is.
    pub width: Length,
    /// How high it is.
    pub height: Length,
    /// The margins at the top, the bottom, the left and the right. Headers and footers are within them.
    pub margins: [Length; 4],
    /// How many columns the main text has.
    pub columns: u16,
    /// The room between two of them.
    pub gap: Length,
    /// The number of the first page.
    pub first_page: u16,
    /// The first page has no header and footer.
    pub title_page: bool,
    /// The fonts with their numbers. Some programs left this out.
    pub fonts: Vec<Font>,
    /// The looks of characters that have a name.
    pub styles: Vec<Style>,
    /// The looks that characters have.
    pub looks: Vec<Look>,
    /// The ways in which paragraphs stand.
    pub rulers: Vec<Ruler>,
    /// How pages with an odd and with an even number are, and then the pages themselves.
    pub pages: Vec<Page>,
    /// How many things were not whole.
    pub damaged: usize,
}

/// A font of a file.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Font {
    /// Its number, by which looks name it.
    pub number: u16,
    /// Its name; empty if the writer did not have the font.
    pub name: String,
    /// The name that a PostScript printer knows it by.
    pub printer_name: String,
}

/// A look with a name.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Style {
    /// Its name.
    pub name: String,
    /// What it looks like.
    pub look: Look,
}

/// How characters look.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Look {
    /// The font's number.
    pub font: u16,
    /// In quarters of a point; 0 is 12 points.
    pub size: u16,
    /// Bits: see `docs/macwrite2.md`.
    pub style: u16,
    /// The number of the colour: 1 is black.
    pub color: u8,
}

/// How a paragraph stands.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Ruler {
    /// 0 left, 1 in the middle, 2 right, 3 both.
    pub alignment: u16,
    /// All lines on one page.
    pub keep_together: bool,
    /// On one page with the next paragraph.
    pub keep_with_next: bool,
    /// The left edge.
    pub left: Length,
    /// Where the first line starts, from that edge.
    pub first: Length,
    /// The right edge, from that of the column.
    pub right: Length,
    /// The room from line to line; as [`Room::Lines`] beyond one line.
    pub spacing: Room,
    /// The room above.
    pub above: Room,
    /// The room below.
    pub below: Room,
    /// Up to twenty.
    pub tabs: Vec<Tab>,
}

/// Room above, below or between lines.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Room {
    /// So much.
    Length(Length),
    /// So many lines, in 65,536ths of one.
    Lines(i32),
}

impl Default for Room {
    fn default() -> Room {
        Room::Length(Length::ZERO)
    }
}

/// A tab stop.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Tab {
    /// 0 left, 1 in the middle, 2 right, 3 with a character there.
    pub kind: u8,
    /// The character that fills the room before it.
    pub leader: u8,
    /// Where it is, from the column's left edge.
    pub position: Length,
    /// The character that stands there, for kind 3.
    pub character: u8,
}

/// A page, or how pages are.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Page {
    /// Its number, counted from 1.
    pub number: u16,
    /// What is on it: first the main text, and then headers, footers or notes.
    pub frames: Vec<Frame>,
}

/// A place with text on a page.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Frame {
    /// The block where its text begins. `None` if it is of a text that began on another page, or the place for the main text.
    pub story: Option<i16>,
    /// Its top, left, bottom and right, from the paper's.
    pub edges: [Length; 4],
    /// The first character of the text that it has.
    pub start: u32,
}

/// A text with its looks.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Story {
    /// Its characters in Mac OS Roman.
    pub text: Vec<u8>,
    /// The number of a look, and how many characters have it.
    pub looks: Vec<(u16, u32)>,
    /// The number of a ruler, and how many characters its paragraph has: one for each paragraph.
    pub rulers: Vec<(u16, u32)>,
    /// The characters that stand for something else.
    pub signs: Vec<Sign>,
    /// The pictures, in the order of their signs.
    pub pictures: Vec<Picture>,
    /// How many things were not whole.
    pub damaged: usize,
}

/// A character that stands for something else.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Sign {
    /// The character.
    pub code: u8,
    /// How many characters it is from the one before it, or from the start.
    pub distance: u32,
    /// For a date or a time that does not change: when that is, in seconds from the start of 1904. Elsewhere it means nothing.
    pub value: u32,
}

/// A picture.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Picture {
    /// Its top, left, bottom and right in points. Only its size counts: it stands where its sign does.
    pub frame: [i16; 4],
    /// The QuickDraw picture, without the 512 bytes that a file of its own would have before it.
    pub data: Vec<u8>,
}

/// Whether these bytes may be a MacWrite II document.
pub fn is_macwrite2(data: &[u8]) -> bool {
    // Behind the first two blocks comes the length of the list of fonts, which never fills 64 kB. Paper has a size, of less than 455 inches.
    let tables = (TABLES as usize - 1) * BLOCK;
    let is_paper = |at: usize| (1..0x8000).contains(&word(data, at).unwrap_or(0));
    data.starts_with(&MAGIC)
        && data.len() >= tables + BLOCK
        && data[tables..tables + 2] == [0, 0]
        && is_paper(HEIGHT)
        && is_paper(WIDTH)
}

impl<'a> File<'a> {
    /// Takes the bytes of a data fork for a MacWrite II file.
    pub fn parse(data: &'a [u8]) -> Result<File<'a>, Error> {
        if is_macwrite2(data) { Ok(File { data }) } else { Err(Error::NotThisFormat) }
    }

    /// The bytes of the file.
    pub fn to_bytes(&self) -> Vec<u8> {
        self.data.to_vec()
    }

    /// What holds for the whole file, and its pages.
    pub fn parts(&self, limits: &Limits) -> Result<Parts, Error> {
        self.parts_within(&mut Budget::new(limits))
    }

    /// The text that begins in a block, as a [`Frame`] names it.
    pub fn story(&self, block: i16, limits: &Limits) -> Result<Story, Error> {
        self.story_within(block, &mut Budget::new(limits))
    }

    pub(crate) fn parts_within(&self, budget: &mut Budget) -> Result<Parts, Error> {
        let head = &self.data[..BLOCK];
        let count = |at: usize| word(head, at).unwrap_or(0);
        let mut chain = Chain::read(self.data, TABLES, budget)?;
        let fonts = fonts(chain.part());
        chain.take(4);
        let styles = chain.word();
        let styles = chain
            .entries::<STYLE>(styles.into())
            .iter()
            .map(|entry| Style { name: mac_roman_text(pascal(entry)), look: look(&entry[34..]) });
        let styles = styles.collect();
        let looks = chain.part().as_chunks::<LOOK>().0.iter().map(|entry| look(&entry[2..])).collect();
        let rulers = chain.part().as_chunks::<RULER>().0.iter().map(ruler).collect();
        let pages = pages(&mut chain, usize::from(count(PAGES)) + 2, budget)?;
        Ok(Parts {
            record: head[RECORD..RECORD + print_record::LENGTH].to_vec(),
            width: length(head, WIDTH),
            height: length(head, HEIGHT),
            margins: [0, 1, 2, 3].map(|side| length(head, MARGINS + 4 * side)),
            columns: count(COLUMNS),
            gap: length(head, GAP),
            first_page: count(FIRST_PAGE),
            title_page: count(FLAGS) & TITLE_PAGE != 0,
            fonts,
            styles,
            looks,
            rulers,
            pages,
            damaged: chain.damaged.into(),
        })
    }

    pub(crate) fn story_within(&self, block: i16, budget: &mut Budget) -> Result<Story, Error> {
        let mut chain = Chain::read(self.data, block, budget)?;
        let length = chain.long() as usize;
        let mut text = Vec::new();
        for piece in chain.part().as_chunks::<PIECE>().0 {
            let [block, used] = [0, 2].map(|at| usize::from(word(piece, at).unwrap_or(0)));
            let from = block.saturating_sub(1) * BLOCK;
            let piece = self.data.get(from..from + used.min(BLOCK)).filter(|_| block > 0).unwrap_or_default();
            budget.memory(piece.len())?;
            text.extend_from_slice(piece);
        }
        let mut damaged = usize::from(text.len() != length);
        let mut runs = || -> Vec<(u16, u32)> {
            let entries = chain.part().as_chunks::<RUN>().0.iter();
            entries.map(|run| (word(run, 0).unwrap_or(0), long(run, 2).unwrap_or(0))).collect()
        };
        let (looks, rulers) = (runs(), runs());
        let signs = chain.part().as_chunks::<SIGN>().0.iter();
        let signs: Vec<_> = signs
            .map(|sign| Sign {
                code: sign[0],
                distance: long(sign, 0).unwrap_or(0) & 0xff_ffff,
                value: long(sign, 4).unwrap_or(0),
            })
            .collect();
        let count = signs.iter().filter(|sign| sign.code == PICTURE_SIGN).count();
        // The last picture comes first.
        let places = chain.entries::<PICTURE>(count).iter().rev();
        let places: Vec<_> = places
            .map(|place| {
                let block = i16::try_from(long(place, 0).unwrap_or(0) as i32).unwrap_or(0);
                let frame = [8, 10, 12, 14].map(|at| word(place, at).unwrap_or(0) as i16);
                (block, long(place, 4), frame)
            })
            .collect();
        damaged += usize::from(chain.damaged);
        let mut pictures = Vec::with_capacity(places.len());
        for (block, length, frame) in places {
            let mut chain = Chain::read(self.data, block, budget)?;
            let data = chain.part().to_vec();
            // Without all of it a picture cannot be drawn.
            let is_whole = !chain.damaged && length == u32::try_from(data.len()).ok() && !data.is_empty();
            pictures.push(Picture { frame, data: if is_whole { data } else { Vec::new() } });
        }
        Ok(Story { text, looks, rulers, signs, pictures, damaged })
    }

    /// The block where the longest text begins, for a file whose pages do not say it.
    pub(crate) fn longest_story(&self, budget: &mut Budget) -> Result<Option<i16>, Error> {
        let mut longest = None;
        for (number, block) in self.data.as_chunks::<BLOCK>().0.iter().enumerate().skip(TABLES as usize) {
            budget.work(BLOCK / 4)?;
            let [length, table] = [0, 4].map(|at| long(block, at).unwrap_or(0) as usize);
            // Each block of the text is named by one entry, and has a character or more.
            let pieces = table / PIECE;
            let is_text = table.is_multiple_of(PIECE) && (length.div_ceil(BLOCK)..=length).contains(&pieces);
            // What stands in this block of the table must name blocks of the file.
            let entries = &block[8..BLOCK - LINK].as_chunks::<PIECE>().0;
            let is_there = |entry: &[u8; PIECE]| {
                let [block, used] = [0, 2].map(|at| usize::from(word(entry, at).unwrap_or(0)));
                block > TABLES as usize && block * BLOCK <= self.data.len() && (1..=BLOCK).contains(&used)
            };
            let is_text = is_text && length > 0 && entries.iter().take(pieces).all(is_there);
            if is_text && longest.is_none_or(|(most, _)| length > most) {
                longest = i16::try_from(number + 1).ok().map(|number| (length, number));
            }
        }
        Ok(longest.map(|(_, number)| number))
    }
}

/// What a chain of blocks has.
struct Chain {
    data: Vec<u8>,
    at: usize,
    /// It ended before it should, or something in it did.
    damaged: bool,
}

impl Chain {
    /// Reads the chain that begins in a block. A negative number is that of a row of blocks, of which the first starts with how many there
    /// are, and only the last names the next one.
    fn read(file: &[u8], first: i16, budget: &mut Budget) -> Result<Chain, Error> {
        let mut chain = Chain { data: Vec::new(), at: 0, damaged: first == 0 };
        let mut next = first;
        // A chain has no block twice.
        let mut left = file.len().div_ceil(BLOCK);
        while next != 0 {
            let from = usize::from(next.unsigned_abs() - 1) * BLOCK;
            let (start, blocks) =
                if next < 0 { (from + 2, word(file, from).unwrap_or(0).into()) } else { (from, 1) };
            if blocks == 0 || blocks > left {
                chain.damaged = true;
                break;
            }
            left -= blocks;
            let end = from + blocks * BLOCK - LINK;
            let part = file.get(start..end.min(file.len())).unwrap_or_default();
            budget.memory(part.len())?;
            budget.work(part.len())?;
            chain.data.extend_from_slice(part);
            next = word(file, end).map_or(0, |link| link as i16);
            chain.damaged |= end + LINK > file.len();
        }
        Ok(chain)
    }

    /// The next bytes, or as many as there are.
    fn take(&mut self, count: usize) -> &[u8] {
        let from = self.at;
        self.at = from.saturating_add(count).min(self.data.len());
        self.damaged |= self.at - from < count;
        &self.data[from..self.at]
    }

    fn word(&mut self) -> u16 {
        word(self.take(2), 0).unwrap_or(0)
    }

    fn long(&mut self) -> u32 {
        long(self.take(4), 0).unwrap_or(0)
    }

    /// A table with its length before it.
    fn part(&mut self) -> &[u8] {
        let length = self.long() as usize;
        self.take(length)
    }

    /// So many entries of a table, each `N` bytes long.
    fn entries<const N: usize>(&mut self, count: usize) -> &[[u8; N]] {
        self.take(count.saturating_mul(N)).as_chunks::<N>().0
    }
}

/// A text with its length in a byte before it.
fn pascal(data: &[u8]) -> &[u8] {
    let [length, text @ ..] = data else { return &[] };
    &text[..usize::from(*length).min(text.len())]
}

fn fonts(table: &[u8]) -> Vec<Font> {
    let count = word(table, 0).unwrap_or(0);
    let mut rest = table.get(2..).unwrap_or_default();
    let mut fonts = Vec::new();
    for _ in 0..count {
        let Some(number) = word(rest, 0) else { break };
        rest = &rest[2..];
        let [name, printer_name] = [(); 2].map(|()| {
            let name = pascal(rest);
            rest = rest.get(1 + name.len()..).unwrap_or_default();
            mac_roman_text(name)
        });
        fonts.push(Font { number, name, printer_name });
    }
    fonts
}

fn look(entry: &[u8]) -> Look {
    let [font, size, style] = [0, 2, 4].map(|at| word(entry, at).unwrap_or(0));
    Look { font, size, style, color: entry.get(6).copied().unwrap_or(1) }
}

fn ruler(entry: &[u8; RULER]) -> Ruler {
    let at = |field: usize| length(entry, 6 + 4 * field);
    let room = |field: usize| match long(entry, 30 + 4 * field) {
        Some(u32::MAX) => Room::Lines(long(entry, 18 + 4 * field).unwrap_or(0) as i32),
        _ => Room::Length(at(3 + field)),
    };
    let tabs = entry[TABS..].as_chunks::<TAB>().0.iter();
    // Behind the last one stands anything.
    let tabs = tabs.take_while(|tab| tab[2..6] != [0xff; 4]).map(|tab| Tab {
        kind: tab[0],
        leader: tab[1],
        position: length(tab, 2),
        character: tab[6],
    });
    Ruler {
        alignment: word(entry, 2).unwrap_or(0),
        keep_together: entry[4] != 0,
        keep_with_next: entry[5] != 0,
        left: at(0),
        first: at(1),
        right: at(2),
        spacing: room(0),
        above: room(1),
        below: room(2),
        tabs: tabs.collect(),
    }
}

/// The pages: how those with an odd number are, how those with an even one are, and then all that there are.
fn pages(chain: &mut Chain, count: usize, budget: &mut Budget) -> Result<Vec<Page>, Error> {
    let mut pages = Vec::new();
    for _ in 0..count {
        let head = chain.take(11);
        if head.len() < 11 || head[..4] != [0; 4] {
            chain.damaged = true;
            break;
        }
        budget.memory(size_of::<Page>())?;
        let mut page = Page { number: word(head, 4).unwrap_or(0), frames: Vec::new() };
        let mut sign = chain.take(1).first().copied();
        while sign.is_some_and(|sign| MORE.contains(&sign)) {
            let common = chain.take(48);
            let kind = common.first().copied().filter(|kind| [WITH_TEXT, MAIN_PLACE].contains(kind));
            let (Some(kind), Some(start)) = (kind, long(common, 44)) else { break };
            let start = start >> 8;
            let edge = |side: usize| {
                let [whole, part] = [28, 36].map(|at| word(common, at + 2 * side).unwrap_or(0));
                Length::new(i64::from(whole) << 16 | i64::from(part), Unit::per_inch(72 << 16))
            };
            let story = word(common, 26).map(|block| block as i16);
            let story = story.filter(|&block| kind == WITH_TEXT && start == 0 && block != 0);
            budget.memory(size_of::<Frame>())?;
            page.frames.push(Frame { story, edges: [0, 1, 2, 3].map(edge), start });
            // What is left of it, before the sign for what comes next.
            chain.take(match (story, start) {
                (Some(_), _) => 30,
                (None, 0) => 42,
                (None, _) => 27,
            });
            sign = chain.take(1).first().copied();
        }
        pages.push(page);
        if sign != Some(END) {
            chain.damaged = true;
            break;
        }
    }
    Ok(pages)
}
