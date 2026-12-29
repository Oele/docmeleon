//! Files made by hand, block by block, as `docs/macwrite2.md` has the format.

#![allow(dead_code, reason = "each test has its own part of it")]

const BLOCK: usize = 256;

/// The number of a look, of 16 bits, and what goes with it, of 32.
pub(crate) type Run = (u16, u32);

pub(crate) fn words(words: &[u16]) -> Vec<u8> {
    words.iter().flat_map(|word| word.to_be_bytes()).collect()
}

/// With its length before it.
fn part(data: &[u8]) -> Vec<u8> {
    [&(data.len() as u32).to_be_bytes()[..], data].concat()
}

fn pascal(text: &str) -> Vec<u8> {
    [&[text.len() as u8], text.as_bytes()].concat()
}

/// Points, with 16 bits behind the point.
pub(crate) fn points(n: f64) -> [u8; 4] {
    ((n * 65536.0) as i32).to_be_bytes()
}

/// Font, size in points, style and colour.
pub(crate) fn look(font: u16, size: u16, style: u16, color: u8) -> Vec<u8> {
    [&words(&[1, font, 4 * size, style])[..], &[color, 0x64]].concat()
}

/// A ruler that says nothing.
pub(crate) fn plain() -> Vec<u8> {
    let mut data = words(&[1]);
    data.resize(202, 0);
    data[30..34].fill(0xff);
    data[44..48].fill(0xff);
    data
}

/// A ruler with bytes at places.
pub(crate) fn ruler(changes: &[(usize, &[u8])]) -> Vec<u8> {
    let mut data = plain();
    for (at, bytes) in changes {
        data[*at..at + bytes.len()].copy_from_slice(bytes);
    }
    data
}

/// A text with what goes with it.
#[derive(Clone, Default)]
pub(crate) struct Story {
    pub(crate) text: Vec<u8>,
    pub(crate) looks: Vec<Run>,
    pub(crate) rulers: Vec<Run>,
    /// In the order of the text: how high, how wide and what.
    pub(crate) pictures: Vec<([u16; 2], Vec<u8>)>,
}

/// All in the first look, and each paragraph with the first ruler.
pub(crate) fn story(text: &[u8]) -> Story {
    let paragraphs = text.split_inclusive(|byte| [0x0b, 0x0c, b'\r'].contains(byte));
    let mut rulers: Vec<Run> = paragraphs.map(|p| (0, p.len() as u32)).collect();
    if text.last().is_none_or(|byte| [0x0b, 0x0c, b'\r'].contains(byte)) {
        rulers.push((0, 0));
    }
    Story { text: text.to_vec(), looks: vec![(0, text.len() as u32)], rulers, pictures: Vec::new() }
}

/// A frame: its top, left, bottom and right, and the number of its text. One without is a place for the main text on a page that shows how pages are, and
/// one that goes on with it on others.
#[derive(Clone, Copy)]
pub(crate) struct Frame(pub [u16; 4], pub Option<usize>);

pub(crate) struct Made {
    /// The height and the width of the paper, and the margins at the top, the bottom, the left and the right.
    pub(crate) paper: [f64; 6],
    pub(crate) columns: u16,
    pub(crate) gap: f64,
    pub(crate) first_page: u16,
    pub(crate) flags: u16,
    pub(crate) fonts: Vec<(u16, &'static str)>,
    /// Looks with a name.
    pub(crate) styles: Vec<(&'static str, Vec<u8>)>,
    pub(crate) looks: Vec<Vec<u8>>,
    pub(crate) rulers: Vec<Vec<u8>>,
    pub(crate) stories: Vec<Story>,
    /// The first two show how pages are.
    pub(crate) pages: Vec<Vec<Frame>>,
    /// Text in blocks that follow each other, instead of a chain.
    pub(crate) in_rows: bool,
}

pub(crate) const MAIN: [u16; 4] = [72, 72, 720, 540];

impl Made {
    /// One page with one text.
    pub(crate) fn new(main: Story) -> Made {
        Made {
            paper: [792.0, 612.0, 72.0, 72.0, 72.0, 72.0],
            columns: 1,
            gap: 12.0,
            first_page: 1,
            flags: 0x0280,
            fonts: vec![(20, "Times"), (21, "Helvetica")],
            styles: Vec::new(),
            looks: vec![look(20, 12, 0, 1)],
            rulers: vec![plain()],
            stories: vec![main],
            pages: vec![vec![Frame(MAIN, None)], vec![Frame(MAIN, None)], vec![Frame(MAIN, Some(0))]],
            in_rows: false,
        }
    }

    pub(crate) fn bytes(&self) -> Vec<u8> {
        let mut file = Blocks { blocks: vec![[0; BLOCK]; 2], in_rows: self.in_rows };
        // What the tables take does not hang on what stands in them.
        let numbers = vec![1; self.stories.len()];
        let tables = file.chain(&self.tables(&numbers));
        let numbers: Vec<i16> = self.stories.iter().map(|story| file.story(story)).collect();
        assert_eq!(tables, 3);
        let written = Blocks { blocks: vec![[0; BLOCK]; 2], in_rows: false }.with(&self.tables(&numbers));
        file.blocks[2..written.len()].copy_from_slice(&written[2..]);
        let head = &mut file.blocks[0];
        head[..4].copy_from_slice(&[0, 0x2e, 0, 0x2e]);
        head[4..0x7c].fill(0x55);
        let mut put = |at: usize, bytes: &[u8]| head[at..at + bytes.len()].copy_from_slice(bytes);
        put(0x7e, &words(&[self.flags]));
        put(0x94, &words(&[self.pages.len() as u16 - 2]));
        for (i, side) in self.paper.iter().enumerate() {
            put(0x96 + 4 * i, &points(side + if i < 2 { 2.5 } else { 0.5 }));
        }
        put(0xae, &words(&[self.columns]));
        put(0xb0, &points(self.gap));
        put(0xca, &words(&[self.first_page]));
        file.blocks.concat()
    }

    fn tables(&self, stories: &[i16]) -> Vec<u8> {
        let mut fonts = words(&[self.fonts.len() as u16]);
        for (number, name) in &self.fonts {
            fonts.extend([&words(&[*number])[..], &pascal(name), &pascal("")].concat());
        }
        let mut data = [part(&fonts), vec![0; 4], words(&[self.styles.len() as u16])].concat();
        for (name, look) in &self.styles {
            let mut name = pascal(name);
            name.resize(34, 0);
            data.extend([&name[..], &look[2..8], &words(&[look[8].into()])].concat());
        }
        data.extend([part(&self.looks.concat()), part(&self.rulers.concat())].concat());
        for (number, page) in self.pages.iter().enumerate() {
            let number = if number < 2 { number + 1 } else { number - 1 } as u16;
            data.extend([&words(&[0, 0, number])[..], &[0xff, 0x77, 0, 0, 0]].concat());
            for (i, frame) in page.iter().enumerate() {
                data.push(u8::from(i == 0));
                data.extend(frame.bytes(number, stories));
            }
            data.push(2);
        }
        data
    }
}

impl Frame {
    fn bytes(&self, page: u16, stories: &[i16]) -> Vec<u8> {
        let (kind, block, start, length) = match self.1 {
            Some(story) if page > 0 && story < stories.len() => (3, stories[story], 0, 78),
            Some(_) => (3, page as i16, 9, 75),
            None => (0xfd, 0, 0, 90),
        };
        let mut data = vec![kind];
        data.resize(length, 0x33);
        data[26..28].copy_from_slice(&block.to_be_bytes());
        data[28..36].copy_from_slice(&words(&self.0));
        data[36..44].fill(0);
        data[44..48].copy_from_slice(&(start << 8 | 0x20_u32).to_be_bytes());
        data
    }
}

struct Blocks {
    blocks: Vec<[u8; BLOCK]>,
    in_rows: bool,
}

impl Blocks {
    fn with(mut self, data: &[u8]) -> Vec<[u8; BLOCK]> {
        self.chain(data);
        self.blocks
    }

    /// Writes a chain, and tells where it begins.
    fn chain(&mut self, data: &[u8]) -> i16 {
        let first = self.blocks.len() as i16 + 1;
        if self.in_rows && first > 3 {
            let count = (data.len() + 4).div_ceil(BLOCK);
            let mut row = [&words(&[count as u16])[..], data].concat();
            row.resize(count * BLOCK, 0);
            self.blocks.extend(row.as_chunks::<BLOCK>().0);
            return -first;
        }
        let count = data.len().div_ceil(BLOCK - 2);
        for (i, part) in data.chunks(BLOCK - 2).enumerate() {
            let mut block = [0; BLOCK];
            block[..part.len()].copy_from_slice(part);
            let next = if i + 1 < count { first + i as i16 + 1 } else { 0 };
            block[BLOCK - 2..].copy_from_slice(&next.to_be_bytes());
            self.blocks.push(block);
        }
        first
    }

    fn story(&mut self, story: &Story) -> i16 {
        let mut pieces = Vec::new();
        for part in story.text.chunks(BLOCK) {
            let mut block = [0; BLOCK];
            block[..part.len()].copy_from_slice(part);
            self.blocks.push(block);
            pieces.extend(words(&[self.blocks.len() as u16, part.len() as u16]));
        }
        let mut signs = Vec::new();
        let mut last = 0;
        let mut count = 0;
        for (at, &byte) in story.text.iter().enumerate() {
            if byte < 0x20 && ![7, 9, 0x0b, 0x0c, 0x0d, 0x1f].contains(&byte) {
                // One of the dates stays as it is; elsewhere this means nothing.
                let value = match byte {
                    0x16 => 2_767_968_988,
                    0x15..=0x1a => 0,
                    _ => 0x7777,
                };
                signs.extend(
                    [u32::from(byte) << 24 | (at - last) as u32, value].map(u32::to_be_bytes).concat(),
                );
                last = at;
                count += usize::from(byte == 4);
            }
        }
        assert_eq!(count, story.pictures.len());
        let runs = |runs: &[Run]| -> Vec<u8> {
            part(
                &runs
                    .iter()
                    .flat_map(|run| [&words(&[run.0])[..], &run.1.to_be_bytes()].concat())
                    .collect::<Vec<_>>(),
            )
        };
        let mut data = (story.text.len() as u32).to_be_bytes().to_vec();
        data.extend([part(&pieces), runs(&story.looks), runs(&story.rulers), part(&signs)].concat());
        for ([height, width], picture) in story.pictures.iter().rev() {
            let block = self.chain(&part(picture)) as i32;
            data.extend([block.to_be_bytes(), (picture.len() as u32).to_be_bytes()].concat());
            data.extend(words(&[0, 0, *height, *width, 0, 0, 9, 9]));
            data.extend([0x33; 38]);
        }
        self.chain(&data)
    }
}
