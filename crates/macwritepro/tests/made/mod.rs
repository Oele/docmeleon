//! Files made by hand, block by block, as `docs/macwritepro.md` has the format.

#![allow(dead_code, reason = "each test has its own part of it")]

const BLOCK: usize = 256;

/// The number of a look or a ruler, of 16 bits, and what goes with it, of 32.
pub(crate) type Run = (u16, u32);

pub(crate) fn words(words: &[u16]) -> Vec<u8> {
    words.iter().flat_map(|word| word.to_be_bytes()).collect()
}

/// With its length before it.
fn part(data: &[u8]) -> Vec<u8> {
    [&(data.len() as u32).to_be_bytes()[..], data].concat()
}

/// A text of 32 bytes with its length in the first.
fn name(text: &str) -> Vec<u8> {
    let mut data = [&[text.len() as u8], text.as_bytes()].concat();
    data.resize(32, 0);
    data
}

/// Points, with 16 bits behind the point.
pub(crate) fn points(n: f64) -> [u8; 4] {
    ((n * 65536.0) as i32).to_be_bytes()
}

fn all_points(all: &[f64]) -> Vec<u8> {
    all.iter().flat_map(|&n| points(n)).collect()
}

/// Bytes at places in others.
fn change(mut data: Vec<u8>, changes: &[(usize, &[u8])]) -> Vec<u8> {
    for (at, bytes) in changes {
        data[*at..at + bytes.len()].copy_from_slice(bytes);
    }
    data
}

/// Font, size in points, style and colour.
pub(crate) fn look(font: u16, size: u16, style: u32, color: u8) -> Vec<u8> {
    let mut data = words(&[1, font, 4 * size]);
    data.extend(style.to_be_bytes());
    data.extend([color, 100]);
    data.extend(words(&[0, 0xffff, 0, 0]));
    data
}

/// The first look with bytes at places.
pub(crate) fn look_with(changes: &[(usize, &[u8])]) -> Vec<u8> {
    change(look(20, 12, 0, 1), changes)
}

/// A ruler that says nothing, with the first style.
pub(crate) fn plain() -> Vec<u8> {
    let mut data = words(&[1]);
    data.resize(192, 0);
    data[26] = 0xff;
    data[34..38].fill(0xff);
    data
}

/// A ruler with bytes at places.
pub(crate) fn ruler(changes: &[(usize, &[u8])]) -> Vec<u8> {
    change(plain(), changes)
}

/// A style for paragraphs.
pub(crate) fn style(text: &str, based_on: u16, next: u16, look: &[u8], ruler: &[u8]) -> Vec<u8> {
    let mut data = [name(text), words(&[0, based_on, next, 0, 0])].concat();
    data.extend(&ruler[2..190]);
    data.resize(0xf2, 0);
    data.extend(&look[2..]);
    data.extend(words(&[0xffff]));
    data
}

/// A style for characters with a look.
pub(crate) fn named_look(text: &str, look: &[u8]) -> Vec<u8> {
    let mut data = name(text);
    data.extend(words(&[0, 0xffff]));
    data.resize(0x30, 0);
    data.extend(&look[2..]);
    data
}

/// A section of so many characters on a new page, with bytes at places.
pub(crate) fn section(length: u32, changes: &[(usize, &[u8])]) -> Vec<u8> {
    let mut data = length.to_be_bytes().to_vec();
    data.resize(216, 0);
    data = change(data, &[(8, &[0, 2, 0, 1]), (0x0e, &[0, 1]), (0x12, &[1, 0, 0, 1]), (0x16, &points(12.0))]);
    change(data, changes)
}

/// A text with what goes with it.
#[derive(Clone, Default)]
pub(crate) struct Story {
    pub(crate) text: Vec<u8>,
    pub(crate) looks: Vec<Run>,
    pub(crate) rulers: Vec<Run>,
    /// What each character 0 is: its kind, and its value.
    pub(crate) signs: Vec<(u8, u32)>,
}

/// All in the first look, and each paragraph with the first ruler.
pub(crate) fn story(text: &[u8]) -> Story {
    signs(text, &[])
}

/// The same, with signs.
pub(crate) fn signs(text: &[u8], signs: &[(u8, u32)]) -> Story {
    let ends = [0x0b, 0x0c, b'\r', 0x0e];
    let mut rulers: Vec<Run> =
        text.split_inclusive(|byte| ends.contains(byte)).map(|p| (0, p.len() as u32)).collect();
    if text.last().is_none_or(|byte| ends.contains(byte)) {
        rulers.push((0, 0));
    }
    let looks = vec![(0, text.len() as u32)];
    Story { text: text.to_vec(), looks, rulers, signs: signs.to_vec() }
}

/// What a frame is, with what only its kind has.
#[derive(Clone)]
pub(crate) enum Kind {
    /// The first character that it has. The first of all has the text itself.
    Main(u32),
    Band,
    Note,
    Text,
    Comment,
    /// Where it stands in the frame, and its bytes.
    Picture([f64; 4], Vec<u8>),
    /// Rows and columns.
    Table(u16, u16),
    /// The first and the last row, the first and the last column, and a height.
    Cell([u16; 4], Option<f64>),
    Other(u16),
}

#[derive(Clone)]
pub(crate) struct Frame {
    pub(crate) kind: Kind,
    pub(crate) number: u16,
    pub(crate) depth: i16,
    /// Its top, left, bottom and right.
    pub(crate) edges: [f64; 4],
    pub(crate) room: [f64; 4],
    /// Bits: 8 stands in the line, 2 is named by a text.
    pub(crate) flags: u8,
    pub(crate) story: Option<usize>,
    /// Colour and pattern.
    pub(crate) fill: [u16; 2],
    /// Colour, pattern, width and kind.
    pub(crate) line: [u16; 4],
}

/// A frame on the page itself.
pub(crate) fn frame(kind: Kind, number: u16, edges: [f64; 4], story: Option<usize>) -> Frame {
    let [fill, line] = [[0, 2], [1, 2]];
    let line = [line[0], line[1], 1, 1];
    Frame { kind, number, depth: 1, edges, room: [0.0; 4], flags: 1, story, fill, line }
}

/// One that stands in the line of a text, as a letter does.
pub(crate) fn in_line(kind: Kind, number: u16, edges: [f64; 4], story: Option<usize>) -> Frame {
    Frame { depth: 2, flags: 0x0b, ..frame(kind, number, edges, story) }
}

pub(crate) struct Made {
    /// The height and the width of the paper, and the margins at the top, the bottom, the left and the right.
    pub(crate) paper: [f64; 6],
    /// Left and right pages differ.
    pub(crate) facing: bool,
    pub(crate) fonts: Vec<(u16, &'static str)>,
    pub(crate) styles: Vec<Vec<u8>>,
    pub(crate) named_looks: Vec<Vec<u8>>,
    pub(crate) looks: Vec<Vec<u8>>,
    pub(crate) rulers: Vec<Vec<u8>>,
    pub(crate) sections: Vec<Vec<u8>>,
    pub(crate) names: [&'static str; 2],
    pub(crate) revision: u32,
    pub(crate) stories: Vec<Story>,
    pub(crate) bands: Vec<Frame>,
    pub(crate) pages: Vec<Vec<Frame>>,
    /// Chains in blocks that follow each other.
    pub(crate) in_rows: bool,
}

pub(crate) const MAIN: [f64; 4] = [72.0, 72.0, 720.0, 540.0];

/// The frame of the main text on the first page.
pub(crate) fn first() -> Frame {
    frame(Kind::Main(0), 1, MAIN, Some(0))
}

/// Its frame on a later page.
pub(crate) fn later(start: u32) -> Frame {
    frame(Kind::Main(start), 2, MAIN, None)
}

impl Made {
    /// One page with one text.
    pub(crate) fn new(main: Story) -> Made {
        Made {
            paper: [792.0, 612.0, 72.0, 72.0, 72.0, 72.0],
            facing: false,
            fonts: vec![(20, "Times"), (21, "Helvetica")],
            styles: vec![style("Default", 0xffff, 0, &look(20, 12, 0, 1), &plain())],
            named_looks: Vec::new(),
            looks: vec![look(20, 12, 0, 1)],
            rulers: vec![plain()],
            sections: vec![section(main.text.len() as u32, &[])],
            names: [""; 2],
            revision: 7,
            stories: vec![main],
            bands: Vec::new(),
            pages: vec![vec![first()]],
            in_rows: false,
        }
    }

    pub(crate) fn bytes(&self) -> Vec<u8> {
        let mut file = Blocks { blocks: vec![[0; BLOCK]; 2], in_rows: self.in_rows };
        // What the tables take does not hang on the numbers of the blocks that they name.
        let tables = file.chain(&self.tables(&mut |_| 1));
        assert_eq!(tables, 3);
        let numbers: Vec<i32> = self.stories.iter().map(|story| file.story(story)).collect();
        let data = self.tables(&mut |frame| match &frame.kind {
            Kind::Picture(_, data) if !data.is_empty() => file.chain(&part(data)),
            // A number that is not that of a text is that of a block.
            _ => frame.story.map_or(0, |story| numbers.get(story).copied().unwrap_or(story as i32)),
        });
        let mut written = Blocks { blocks: vec![[0; BLOCK]; 2], in_rows: false };
        written.chain(&data);
        file.blocks[2..written.blocks.len()].copy_from_slice(&written.blocks[2..]);
        let head = &mut file.blocks[0];
        head[..4].copy_from_slice(&[0, 4, 0, 4]);
        head[4..0x7c].fill(0x55);
        let mut put = |at: usize, bytes: &[u8]| head[at..at + bytes.len()].copy_from_slice(bytes);
        put(0x84, &words(&[if self.facing { 0x5f01 } else { 0x5701 }]));
        put(0x94, &all_points(&self.paper));
        put(0xd2, b"\0\x09\0\x01\x05\x05\x05\x06\x01\x04\x01MP\x04\x04\x06");
        file.blocks.concat()
    }

    fn tables(&self, block: &mut dyn FnMut(&Frame) -> i32) -> Vec<u8> {
        let mut data = [part(&self.styles.concat()), part(&self.named_looks.concat())].concat();
        // Three things that are not known. The first need not be there.
        data.extend([&words(&[3])[..], &if self.in_rows { vec![0xff; 4] } else { part(&[1; 8]) }].concat());
        let mut fonts = words(&[self.fonts.len() as u16]);
        for (number, name) in &self.fonts {
            fonts.extend([&words(&[*number])[..], &[name.len() as u8], name.as_bytes()].concat());
        }
        data.extend(part(&fonts));
        let mut unknowns = words(&[2]);
        for (kind, unknown) in [(11000_u16, &b"abc"[..]), (10000, b"")] {
            unknowns.extend([&kind.to_be_bytes()[..], &part(unknown)].concat());
        }
        data.extend(unknowns);
        data.extend([part(&self.looks.concat()), part(&self.rulers.concat())].concat());
        data.extend([part(&section(0, &[])), part(&self.sections.concat())].concat());
        for name in self.names {
            data.extend([&words(&[name.len() as u16])[..], name.as_bytes()].concat());
        }
        data.extend(self.revision.to_be_bytes());
        data.extend([0; 24]);
        data.extend([&words(&[4])[..], b"Disk", &[0; 8]].concat());
        for (number, frames) in std::iter::once(&self.bands).chain(&self.pages).enumerate() {
            let mut depth = 0;
            for frame in frames {
                data.extend((frame.depth - depth).to_be_bytes());
                depth = frame.depth;
                let frame = frame.bytes(block(frame), number < self.pages.len(), number == 1);
                data.extend((frame.len() as u32 - 6).to_be_bytes());
                data.extend(frame);
            }
            data.extend([0x7f, 0xff]);
        }
        // What stands behind the last page means nothing.
        data.extend([0, 1, 0, 0, 0, 90, 5]);
        data
    }
}

impl Frame {
    fn bytes(&self, block: i32, goes_on: bool, is_first: bool) -> Vec<u8> {
        let (kind, own, length) = match self.kind {
            Kind::Main(_) => (5, 5, if is_first { 92 } else { 90 }),
            Kind::Band => (6, 6, 92),
            Kind::Note => (7, 7, 92),
            Kind::Text => (4, 4, 92),
            Kind::Comment => (11000, 4, 166),
            Kind::Picture(..) => (8, 8, 130),
            Kind::Table(..) => (10000, 3, 90),
            Kind::Cell(..) => (10100, 4, 148),
            Kind::Other(kind) => (kind, kind, 80),
        };
        let mut data = words(&[kind, kind, own]);
        data.extend([all_points(&self.edges), all_points(&self.room)].concat());
        data.extend([self.flags << 4, 0, 0, 0]);
        data.extend(if is_first || !matches!(self.kind, Kind::Main(_)) { block } else { 0 }.to_be_bytes());
        data.extend(words(&[self.number, 4]));
        data.resize(64, 0);
        data.extend(words(&[&self.fill[..], &self.line].concat()));
        data.resize(length, 0);
        let end = length - 56;
        let mut put = |at: usize, bytes: &[u8]| data[at..at + bytes.len()].copy_from_slice(bytes);
        match &self.kind {
            Kind::Main(start) => {
                put(76, &u32::from(goes_on).to_be_bytes());
                put(84, if is_first { &[9; 4] } else { &[0; 4] });
                if !is_first {
                    put(84, &start.to_be_bytes());
                }
            }
            Kind::Picture(edges, data) => {
                put(78, &all_points(edges));
                put(110, &(data.len() as u32).to_be_bytes());
            }
            Kind::Table(rows, columns) => put(84, &words(&[*rows, *columns])),
            Kind::Cell(place, height) => {
                for side in 0..4 {
                    // At the top a line of a point, left none, below a thin one, and at the right a double red one.
                    let line = [[1, 2, 3, 1], [1, 2, 1, 1], [1, 2, 2, 1], [27, 2, 4, 2]][side as usize];
                    put(end + 10 * usize::from(side), &words(&[&line[..], &[side]].concat()));
                }
                put(end + 40, &words(place));
                put(end + 48, &[if height.is_some() { 0x0c } else { 0x04 }]);
                put(end + 50, &points(height.unwrap_or(0.0)));
            }
            _ => {}
        }
        data
    }
}

struct Blocks {
    blocks: Vec<[u8; BLOCK]>,
    in_rows: bool,
}

impl Blocks {
    /// Writes a chain, and tells where it begins.
    fn chain(&mut self, data: &[u8]) -> i32 {
        let first = self.blocks.len() as i32 + 1;
        if self.in_rows && first > 3 {
            let count = (data.len() + 8).div_ceil(BLOCK);
            let mut row = [&(count as u32).to_be_bytes()[..], data].concat();
            row.resize(count * BLOCK, 0);
            self.blocks.extend(row.as_chunks::<BLOCK>().0);
            return -first;
        }
        let count = data.len().div_ceil(BLOCK - 4);
        for (i, part) in data.chunks(BLOCK - 4).enumerate() {
            let mut block = [0; BLOCK];
            block[..part.len()].copy_from_slice(part);
            let next = if i + 1 < count { first + i as i32 + 1 } else { 0 };
            block[BLOCK - 4..].copy_from_slice(&next.to_be_bytes());
            self.blocks.push(block);
        }
        first
    }

    fn story(&mut self, story: &Story) -> i32 {
        let mut pieces = Vec::new();
        for part in story.text.chunks(BLOCK) {
            let mut block = [0; BLOCK];
            block[..part.len()].copy_from_slice(part);
            self.blocks.push(block);
            pieces.extend((self.blocks.len() as u32).to_be_bytes());
            pieces.extend(words(&[part.len() as u16]));
        }
        let places = story.text.iter().enumerate().filter(|byte| *byte.1 == 0).map(|byte| byte.0);
        let mut last = 0;
        let mut signs = Vec::new();
        for (place, (kind, value)) in places.zip(&story.signs) {
            signs.extend([*kind, 0]);
            signs.extend([(place - last) as u32, *value].map(u32::to_be_bytes).concat());
            last = place;
        }
        let runs = |runs: &[Run]| -> Vec<u8> {
            let runs = runs.iter().flat_map(|run| [&words(&[run.0])[..], &run.1.to_be_bytes()].concat());
            part(&runs.collect::<Vec<_>>())
        };
        let length = (story.text.len() as u32).to_be_bytes();
        let data = [&length[..], &part(&pieces), &runs(&story.looks), &runs(&story.rulers), &part(&signs)];
        self.chain(&data.concat())
    }
}
