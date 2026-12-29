//! The parts of a MacWrite Pro file.
//!
//! A file is a row of blocks of 256 bytes, counted from 1. All but the text itself stands in chains of blocks: the last four bytes of each name
//! the next one. The chain from block 3 on has the tables that hold for the whole document, and then its frames, page by page;
//! a frame names the block where the chain of its text or its picture begins. Nothing here fails on damage: a table ends where the file does.

use docmeleon_core::{Budget, Error, Length, Limits, Unit};
use docmeleon_packing::charset::mac_roman_text;
use docmeleon_packing::print_record;

/// How long a block is, and how much of it a chain has.
const BLOCK: usize = 256;
const LINK: usize = 4;
/// How each file starts.
const MAGIC: [u8; 4] = [0, 4, 0, 4];
/// What stands in every head: which program and which form this is.
const MARK: usize = 0xd2;
const MARKED: [u8; 16] = [0, 9, 0, 1, 5, 5, 5, 6, 1, 4, 1, b'M', b'P', 4, 4, 6];
/// The block with the tables of the document.
const TABLES: i32 = 3;

/// Where in the first block things are.
const RECORD: usize = 4;
const FLAGS: usize = 0x84;
const HEIGHT: usize = 0x94;
const WIDTH: usize = 0x98;
const MARGINS: usize = 0x9c;

/// A flag: left and right pages differ.
const FACING: u16 = 0x0800;

/// How long the entries of tables are.
const STYLE: usize = 262;
const NAMED_LOOK: usize = 66;
const LOOK: usize = 20;
const RULER: usize = 192;
const SECTION: usize = 216;
/// How many columns can have a width of their own.
const COLUMNS: usize = 20;
const TAB: usize = 8;
const RUN: usize = 6;
const PIECE: usize = 6;
const SIGN: usize = 10;

/// How long a frame is that has nothing of its kind yet, and what comes after the length that it says.
const FRAME: usize = 76;
const BEYOND: usize = 6;
/// What stands before a frame if there is none and the page ends.
const END: i16 = 0x7fff;
/// The number of the pattern that does not show.
const NOTHING: u16 = 1;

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

fn lengths<const N: usize>(data: &[u8], at: usize) -> [Length; N] {
    std::array::from_fn(|field| length(data, at + 4 * field))
}

/// A MacWrite Pro file.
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
    /// Left and right pages differ.
    pub facing: bool,
    /// The styles of paragraphs. The first is the one that all begins with.
    pub styles: Vec<Style<Ruler>>,
    /// The styles of characters.
    pub named_looks: Vec<Style<()>>,
    /// The fonts with their numbers.
    pub fonts: Vec<Font>,
    /// The looks that characters have.
    pub looks: Vec<Look>,
    /// The ways in which paragraphs stand.
    pub rulers: Vec<Ruler>,
    /// The sections.
    pub sections: Vec<Section>,
    /// Two names that the program knew: of whom, is not known.
    pub names: [String; 2],
    /// How often the document was saved.
    pub revision: u32,
    /// The headers and footers, with what is in them.
    pub bands: Vec<Frame>,
    /// The pages.
    pub pages: Vec<Page>,
    /// How many things were not whole.
    pub damaged: usize,
}

/// A font of a file.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Font {
    /// Its number, by which looks name it.
    pub number: u16,
    /// Its name.
    pub name: String,
}

/// A look, or a look and a ruler, with a name.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Style<R> {
    /// Its name.
    pub name: String,
    /// The number of the style that it was made from.
    pub based_on: Option<u16>,
    /// The number of the style of the paragraph that is typed after one of this style.
    pub next: Option<u16>,
    /// How its characters look.
    pub look: Look,
    /// How its paragraphs stand.
    pub ruler: R,
}

/// How characters look.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Look {
    /// The font's number. 0xFFFF in a style for characters, as in the fields below, says nothing.
    pub font: u16,
    /// In quarters of a point; 0 is 12 points.
    pub size: u16,
    /// Bits: see `docs/macwritepro.md`.
    pub style: u32,
    /// The number of the colour: 1 is black.
    pub color: u8,
    /// The number of a country on a Macintosh, for the language: 0 is the United States.
    pub region: i16,
    /// The number of its style, if it has one.
    pub named: Option<u16>,
    /// Room between letters, in hundredths of the letters' size.
    pub tracking: i16,
}

/// How a paragraph stands.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Ruler {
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
    /// 0 left, 1 in the middle, 2 right, 3 both. 0x40: on one page with the next paragraph. 0x80: all lines on one page.
    pub alignment: u8,
    /// Up to twenty.
    pub tabs: Vec<Tab>,
    /// The number of its style, if it has one.
    pub style: Option<u16>,
}

/// Room above, below or between lines.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Room {
    /// So much.
    Length(Length),
    /// So many lines, in 65,536ths of one.
    Lines(i32),
}

impl Edge {
    /// Whether there is something to see.
    pub fn is_shown(&self) -> bool {
        self.pattern != NOTHING && self.width > 1
    }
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

/// A part of the main text with its own pages and columns.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Section {
    /// How many characters it has.
    pub length: u32,
    /// 1 on the next line, 2 on the next page, 3 on the next left page, 4 on the next right page.
    pub start: u16,
    /// What the numbers of its pages look like: 1 for 1, 2, 3.
    pub number_kind: u16,
    /// The number of its first page, if it does not go on from the section before.
    pub first_page: Option<u16>,
    /// Its first page has no header and footer.
    pub title_page: bool,
    /// How many columns it has.
    pub columns: u16,
    /// The room between two of them, if they are all as wide.
    pub gap: Length,
    /// The left and the right edge of each, from the left margin, if they are not.
    pub edges: Vec<[Length; 2]>,
    /// The numbers of the frames with the header and the footer of left pages, and with those of right pages. 0 for none.
    pub bands: [[u32; 2]; 2],
}

/// A page.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Page {
    /// The first character of the main text that it has.
    pub start: u32,
    /// What is on it: first the main text, and then what stands in it or beside it.
    pub frames: Vec<Frame>,
}

/// A place on a page with something in it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Frame {
    /// Its number.
    pub number: u16,
    /// What it shows.
    pub shows: Shows,
    /// How deep it is in others: 1 for one that stands on the page itself.
    pub depth: u16,
    /// Its top, left, bottom and right, from the paper's.
    pub edges: [Length; 4],
    /// The room that its lines take, in the same order.
    pub room: [Length; 4],
    /// A character of a text stands for it.
    pub in_text: bool,
    /// It stands in the line of that character, as a letter does.
    pub in_line: bool,
    /// The block where its text or its picture begins. `None` if it has none.
    pub block: Option<i32>,
    /// The number of the colour behind it, if it has one.
    pub fill: Option<u16>,
    /// The line around it. A cell has four of its own.
    pub line: Edge,
}

/// What a frame shows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Shows {
    /// The main text.
    Main,
    /// A header or a footer. The sections say which.
    Band,
    /// A footnote.
    Note,
    /// A text beside the main one.
    Text,
    /// A picture.
    Picture(Picture),
    /// A table. Its cells are the frames in it.
    Table {
        /// How many rows it has.
        rows: u16,
        /// How many columns.
        columns: u16,
    },
    /// A cell of the table.
    Cell(Cell),
    /// What a reader has stuck on the page.
    Comment,
    /// A frame of a kind that is not known.
    Other(u16),
}

/// Where a picture stands in its frame.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Picture {
    /// Its top, left, bottom and right, from those of the room within the frame's lines.
    pub edges: [Length; 4],
    /// How many bytes it has.
    pub length: u32,
}

/// A cell.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Cell {
    /// The first and the last row that it is in, counted from 1.
    pub rows: [u16; 2],
    /// The first and the last column.
    pub columns: [u16; 2],
    /// The lines at its top, left, bottom and right.
    pub lines: [Edge; 4],
    /// How high it is at the least, if that was said.
    pub height: Option<Length>,
}

/// A line around a frame or along a side of a cell.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Edge {
    /// The number of its colour.
    pub color: u16,
    /// 1 for a line that does not show.
    pub pattern: u16,
    /// 1 none, 2 a quarter of a point, 3 one point, 4 two, 5 four.
    pub width: u16,
    /// 1 one line, 2 two, 3 and 4 a thin and a thick one.
    pub kind: u16,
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
    /// What each character 0 stands for.
    pub signs: Vec<Sign>,
    /// How many things were not whole.
    pub damaged: usize,
}

/// A character that stands for something else.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Sign {
    /// What kind of thing: see `docs/macwritepro.md`.
    pub kind: u8,
    /// Which character of the text it is.
    pub place: u64,
    /// The number of the frame, or how to show it.
    pub value: u32,
}

/// Whether these bytes may be a MacWrite Pro document.
pub fn is_macwritepro(data: &[u8]) -> bool {
    data.starts_with(&MAGIC)
        && data.len() > (TABLES as usize - 1) * BLOCK
        && data[MARK..MARK + MARKED.len()] == MARKED
}

impl<'a> File<'a> {
    /// Takes the bytes of a data fork for a MacWrite Pro file.
    pub fn parse(data: &'a [u8]) -> Result<File<'a>, Error> {
        if is_macwritepro(data) { Ok(File { data }) } else { Err(Error::NotThisFormat) }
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
    pub fn story(&self, block: i32, limits: &Limits) -> Result<Story, Error> {
        self.story_within(block, &mut Budget::new(limits))
    }

    /// The QuickDraw picture that begins in a block, without the 512 bytes that a file of its own would have before it. Empty if it is not whole.
    pub fn picture(&self, block: i32, length: u32, limits: &Limits) -> Result<Vec<u8>, Error> {
        self.picture_within(block, length, &mut Budget::new(limits))
    }

    pub(crate) fn parts_within(&self, budget: &mut Budget) -> Result<Parts, Error> {
        let head = &self.data[..BLOCK];
        let mut chain = Chain::read(self.data, TABLES, budget)?;
        // What the tables come to takes less than ten times the room that they have.
        budget.memory(chain.data.len().saturating_mul(10))?;
        let styles = chain.part().as_chunks::<STYLE>().0.iter();
        let styles = styles.map(|entry| Style {
            name: mac_roman_text(pascal(&entry[..0x20])),
            based_on: number(entry, 0x22),
            next: number(entry, 0x24),
            look: look(&entry[0xf2..]),
            ruler: ruler(&entry[0x2a..]),
        });
        let styles = styles.collect();
        let named_looks = chain.part().as_chunks::<NAMED_LOOK>().0.iter();
        let named_looks = named_looks.map(|entry| Style {
            name: mac_roman_text(pascal(&entry[..0x20])),
            based_on: number(entry, 0x22),
            next: None,
            look: Look { named: None, ..look(&entry[0x30..]) },
            ruler: (),
        });
        let named_looks = named_looks.collect();
        chain.take(2);
        chain.part();
        let fonts = fonts(chain.part());
        for _ in 0..chain.word() {
            chain.take(2);
            chain.part();
            if chain.damaged {
                break;
            }
        }
        let looks = chain.part().as_chunks::<LOOK>().0.iter().map(|entry| look(&entry[2..])).collect();
        let rulers = chain.part().as_chunks::<RULER>().0.iter().map(|entry| ruler(&entry[2..])).collect();
        // First the one that new ones are made from.
        chain.part();
        let sections = chain.part().as_chunks::<SECTION>().0.iter().map(section).collect();
        let name = |chain: &mut Chain| {
            let length = chain.word().into();
            mac_roman_text(chain.take(length))
        };
        let names = [name(&mut chain), name(&mut chain)];
        let revision = chain.long();
        chain.take(24);
        name(&mut chain);
        chain.take(8);
        let (bands, _) = frames(&mut chain);
        let mut pages = Vec::new();
        while !chain.damaged {
            let (frames, start_and_next) = frames(&mut chain);
            let Some((start, next)) = start_and_next else {
                chain.damaged = true;
                break;
            };
            // The first page does not say it.
            let start = if pages.is_empty() { 0 } else { start };
            pages.push(Page { start, frames });
            // Behind the last page stands anything.
            if next == 0 {
                break;
            }
        }
        Ok(Parts {
            record: head[RECORD..RECORD + print_record::LENGTH].to_vec(),
            width: length(head, WIDTH),
            height: length(head, HEIGHT),
            margins: lengths(head, MARGINS),
            facing: word(head, FLAGS).unwrap_or(0) & FACING != 0,
            styles,
            named_looks,
            fonts,
            looks,
            rulers,
            sections,
            names,
            revision,
            bands,
            pages,
            damaged: chain.damaged.into(),
        })
    }

    pub(crate) fn story_within(&self, block: i32, budget: &mut Budget) -> Result<Story, Error> {
        let mut chain = Chain::read(self.data, block, budget)?;
        budget.memory(chain.data.len().saturating_mul(3))?;
        let length = chain.long() as usize;
        let mut text = Vec::new();
        for piece in chain.part().as_chunks::<PIECE>().0 {
            let block = long(piece, 0).unwrap_or(0) as usize;
            let used = usize::from(word(piece, 4).unwrap_or(0)).min(BLOCK);
            let from = block.checked_sub(1).and_then(|before| before.checked_mul(BLOCK));
            let piece =
                from.and_then(|from| self.data.get(from..from.checked_add(used)?)).unwrap_or_default();
            budget.memory(piece.len())?;
            text.extend_from_slice(piece);
        }
        let mut runs = || -> Vec<(u16, u32)> {
            let entries = chain.part().as_chunks::<RUN>().0.iter();
            entries.map(|run| (word(run, 0).unwrap_or(0), long(run, 2).unwrap_or(0))).collect()
        };
        let (looks, rulers) = (runs(), runs());
        let mut place = 0;
        let signs = chain.part().as_chunks::<SIGN>().0.iter();
        let signs = signs.map(|sign| {
            place += u64::from(long(sign, 2).unwrap_or(0));
            Sign { kind: sign[0], place, value: long(sign, 6).unwrap_or(0) }
        });
        let signs = signs.collect();
        let damaged = usize::from(text.len() != length) + usize::from(chain.damaged);
        Ok(Story { text, looks, rulers, signs, damaged })
    }

    /// The block where the longest text begins, for a file whose pages do not say it.
    pub(crate) fn longest_story(&self, budget: &mut Budget) -> Result<Option<i32>, Error> {
        let mut longest: Option<(usize, i32)> = None;
        for (number, block) in self.data.as_chunks::<BLOCK>().0.iter().enumerate().skip(TABLES as usize) {
            budget.work(BLOCK / 4)?;
            // By itself, or the first of a row.
            for (start, sign) in [(0, 1), (4, -1)] {
                let [length, table] = [start, start + 4].map(|at| long(block, at).unwrap_or(0) as usize);
                // Each block of the text is named by one entry, and has a character or more.
                let pieces = table / PIECE;
                let is_text =
                    table.is_multiple_of(PIECE) && (length.div_ceil(BLOCK)..=length).contains(&pieces);
                // What stands in this block of the table must name blocks of the file.
                let entries = &block[start + 8..BLOCK - LINK].as_chunks::<PIECE>().0;
                let is_there = |entry: &[u8; PIECE]| {
                    let block = long(entry, 0).unwrap_or(0) as usize;
                    let used = usize::from(word(entry, 4).unwrap_or(0));
                    (TABLES as usize + 1..=self.data.len() / BLOCK).contains(&block)
                        && (1..=BLOCK).contains(&used)
                };
                let is_text = is_text && length > 0 && entries.iter().take(pieces).all(is_there);
                if !is_text || longest.is_some_and(|(most, _)| length <= most) {
                    continue;
                }
                // Data of pictures can look the same so far.
                let Ok(first) = i32::try_from(number + 1) else { break };
                let story = self.story_within(sign * first, budget)?;
                let has_all = |runs: &[(u16, u32)]| {
                    runs.iter().map(|run| u64::from(run.1)).sum::<u64>() == length as u64
                };
                if story.damaged == 0 && has_all(&story.looks) && has_all(&story.rulers) {
                    longest = Some((length, sign * first));
                }
            }
        }
        Ok(longest.map(|(_, number)| number))
    }

    pub(crate) fn picture_within(
        &self,
        block: i32,
        length: u32,
        budget: &mut Budget,
    ) -> Result<Vec<u8>, Error> {
        let mut chain = Chain::read(self.data, block, budget)?;
        let data = chain.part().to_vec();
        // Without all of it a picture cannot be drawn.
        let is_whole = !chain.damaged && length as usize == data.len();
        Ok(if is_whole { data } else { Vec::new() })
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
    fn read(file: &[u8], first: i32, budget: &mut Budget) -> Result<Chain, Error> {
        let mut chain = Chain { data: Vec::new(), at: 0, damaged: first == 0 };
        let mut next = first;
        // A chain has no block twice.
        let mut left = file.len().div_ceil(BLOCK);
        while next != 0 {
            let from = (next.unsigned_abs() as usize - 1).saturating_mul(BLOCK);
            let (start, blocks) = if next < 0 {
                (from.saturating_add(4), long(file, from).unwrap_or(0) as usize)
            } else {
                (from, 1)
            };
            if blocks == 0 || blocks > left || from >= file.len() {
                chain.damaged = true;
                break;
            }
            left -= blocks;
            let end = from + blocks * BLOCK - LINK;
            let part = file.get(start..end.min(file.len())).unwrap_or_default();
            budget.memory(part.len())?;
            budget.work(part.len())?;
            chain.data.extend_from_slice(part);
            next = long(file, end).map_or(0, |link| link as i32);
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

    /// A table with its length before it. A length of -1 says that there is none.
    fn part(&mut self) -> &[u8] {
        match self.long() {
            u32::MAX => &[],
            length => self.take(length as usize),
        }
    }
}

/// A text with its length in a byte before it.
fn pascal(data: &[u8]) -> &[u8] {
    let [length, text @ ..] = data else { return &[] };
    &text[..usize::from(*length).min(text.len())]
}

/// The number of something, or that there is none.
fn number(entry: &[u8], at: usize) -> Option<u16> {
    word(entry, at).filter(|&number| number != u16::MAX)
}

fn fonts(table: &[u8]) -> Vec<Font> {
    let count = word(table, 0).unwrap_or(0);
    let mut rest = table.get(2..).unwrap_or_default();
    let mut fonts = Vec::new();
    for _ in 0..count {
        let Some(number) = word(rest, 0) else { break };
        let name = pascal(&rest[2..]);
        fonts.push(Font { number, name: mac_roman_text(name) });
        rest = rest.get(3 + name.len()..).unwrap_or_default();
    }
    fonts
}

fn look(entry: &[u8]) -> Look {
    let at = |at: usize| word(entry, at).unwrap_or(0);
    Look {
        font: at(0),
        size: at(2),
        style: long(entry, 4).unwrap_or(0),
        color: entry.get(8).copied().unwrap_or(1),
        region: at(10) as i16,
        named: number(entry, 12),
        tracking: at(14) as i16,
    }
}

/// Three edges, three rooms with what each is in, the alignment, the tab stops and the number of the style.
fn ruler(entry: &[u8]) -> Ruler {
    let room = |field: usize| match entry.get(24 + field) {
        Some(0xff) => Room::Lines(long(entry, 12 + 4 * field).unwrap_or(0) as i32),
        _ => Room::Length(length(entry, 12 + 4 * field)),
    };
    let tabs = entry.get(28..188).unwrap_or_default().as_chunks::<TAB>().0.iter();
    // Behind the last one stands anything.
    let tabs = tabs.take_while(|tab| tab[2..6] != [0xff; 4]).map(|tab| Tab {
        kind: tab[0],
        leader: tab[1],
        position: length(tab, 2),
        character: tab[6],
    });
    let [left, first, right] = lengths(entry, 0);
    Ruler {
        left,
        first,
        right,
        spacing: room(0),
        above: room(1),
        below: room(2),
        alignment: entry.get(27).copied().unwrap_or(0),
        tabs: tabs.collect(),
        style: number(entry, 188),
    }
}

fn section(entry: &[u8; SECTION]) -> Section {
    let at = |at: usize| word(entry, at).unwrap_or(0);
    let band = |field: usize| long(entry, 0xc8 + 4 * field).unwrap_or(0);
    let edges = if at(0x12) == 0 { usize::from(at(0x14)).min(COLUMNS) } else { 0 };
    Section {
        length: long(entry, 0).unwrap_or(0),
        start: at(8),
        number_kind: at(0x0a),
        first_page: (entry[0x0c] == 1).then(|| at(0x0e)),
        title_page: at(0x10) == 1,
        columns: at(0x14),
        gap: length(entry, 0x16),
        edges: (0..edges).map(|column| lengths(entry, 0x1a + 8 * column)).collect(),
        bands: [[band(0), band(1)], [band(2), band(3)]],
    }
}

/// A list of frames, and if the main text is in it, the first character of that and the number of the next frame that goes on with it.
/// Before each stands how much deeper it is than the one before.
fn frames(chain: &mut Chain) -> (Vec<Frame>, Option<(u32, u32)>) {
    let mut frames = Vec::new();
    let mut main = None;
    let mut depth = 0u16;
    loop {
        let deeper = chain.word() as i16;
        if deeper == END || chain.damaged {
            return (frames, main);
        }
        let length = chain.long() as usize;
        depth = depth.saturating_add_signed(deeper);
        let entry = chain.take(length.saturating_add(BEYOND));
        if deeper > 1 || entry.len() < FRAME {
            chain.damaged = true;
            return (frames, main);
        }
        let at = |at: usize| word(entry, at).unwrap_or(0);
        let long_at = |at: usize| long(entry, at).unwrap_or(0);
        let shows = match at(2) {
            4 => Shows::Text,
            5 => {
                main.get_or_insert((long_at(84), long_at(76)));
                Shows::Main
            }
            6 => Shows::Band,
            7 => Shows::Note,
            8 => Shows::Picture(Picture { edges: lengths(entry, 78), length: long_at(110) }),
            10_000 => Shows::Table { rows: at(84), columns: at(86) },
            10_100 if entry.len() >= FRAME + 56 => Shows::Cell(cell(&entry[entry.len() - 56..])),
            11_000 => Shows::Comment,
            kind => Shows::Other(kind),
        };
        frames.push(Frame {
            number: at(46),
            shows,
            depth,
            edges: lengths(entry, 6),
            room: lengths(entry, 22),
            in_text: entry[38] & 0x20 != 0,
            in_line: entry[38] & 0x80 != 0,
            block: Some(long_at(42) as i32).filter(|&block| block != 0),
            fill: (at(66) != NOTHING).then(|| at(64)),
            line: edge(entry, 68),
        });
    }
}

fn edge(entry: &[u8], at: usize) -> Edge {
    let [color, pattern, width, kind] = std::array::from_fn(|field| word(entry, at + 2 * field).unwrap_or(0));
    Edge { color, pattern, width, kind }
}

/// The end of a cell's frame: its lines and its place in the table.
fn cell(entry: &[u8]) -> Cell {
    let at = |at: usize| word(entry, at).unwrap_or(0);
    Cell {
        rows: [at(40), at(42)],
        columns: [at(44), at(46)],
        lines: std::array::from_fn(|side| edge(entry, 10 * side)),
        height: (entry[48] & 0x08 != 0).then(|| length(entry, 50)),
    }
}
