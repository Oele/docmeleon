//! Makes files of Papyrus, block by block.

#![allow(dead_code, reason = "not every test needs all of it")]

/// A number of any length.
pub(crate) fn number(number: u32) -> Vec<u8> {
    let mut out = vec![(number & 0x7f) as u8];
    let mut left = number >> 7;
    while left > 0 {
        out.insert(0, 0x80 | (left & 0x7f) as u8);
        left >>= 7;
    }
    out
}

/// Letters, with the codes that stand for some of them.
pub(crate) fn letters(text: &str) -> Vec<u8> {
    let of = |letter: char| match letter {
        ' ' => vec![0x1e],
        '\u{a0}' => vec![0x20],
        '\t' => vec![0x1c],
        '\u{ad}' => vec![0x1b],
        letter => number(letter.into()),
    };
    text.chars().flat_map(of).collect()
}

/// A code for letters.
pub(crate) fn set(code: u8, to: u32) -> Vec<u8> {
    [vec![code], number(to)].concat()
}

/// A code for paragraphs.
pub(crate) fn code(code: u8, to: u32) -> Vec<u8> {
    [vec![0, code], number(to)].concat()
}

/// A code with bytes.
pub(crate) fn bytes(code: u8, data: &[u8]) -> Vec<u8> {
    [vec![0, code], number(data.len() as u32), data.to_vec()].concat()
}

/// Letters with their length before them.
pub(crate) fn short(data: &[u8]) -> Vec<u8> {
    [&[data.len() as u8], data].concat()
}

/// How a line ends.
pub(crate) const END: u16 = 0;
pub(crate) const AT_SPACE: u16 = 1;
pub(crate) const WITHIN: u16 = 2;
pub(crate) const BREAK: u16 = 4;
pub(crate) const PAGE: u16 = 7;
/// It begins a paragraph.
pub(crate) const NEW: u16 = 0x80;

/// Kinds of frames.
pub(crate) const BODY: u8 = 0x81;
pub(crate) const TEMPLATE: u8 = 0x80;
pub(crate) const NOTES: u8 = 0x82;
pub(crate) const HEADER: u8 = 1;
pub(crate) const FOOTER: u8 = 2;
pub(crate) const CELL: u8 = 3;
pub(crate) const FREE: u8 = 0;

/// Makes the parts of a file.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Maker {
    pub(crate) version: u16,
    pub(crate) is_big: bool,
}

pub(crate) const NOW: Maker = Maker { version: 8027, is_big: false };

/// An object with its lines.
pub(crate) type Item = Vec<u8>;

impl Maker {
    pub(crate) fn word(&self, number: u16) -> [u8; 2] {
        if self.is_big { number.to_be_bytes() } else { number.to_le_bytes() }
    }

    pub(crate) fn long(&self, number: u32) -> [u8; 4] {
        if self.is_big { number.to_be_bytes() } else { number.to_le_bytes() }
    }

    /// A line of so many tokens.
    pub(crate) fn line(&self, bits: u16, tokens: &[Vec<u8>]) -> Vec<u8> {
        let head = if self.version < 3000 { vec![bits as u8] } else { self.word(bits).to_vec() };
        let record = [head, number(4480), number(3000), number(1000), number(0), tokens.concat()].concat();
        [number(record.len() as u32), record].concat()
    }

    /// A paragraph of one line.
    pub(crate) fn text(&self, tokens: &[Vec<u8>]) -> Vec<u8> {
        self.line(NEW | END, tokens)
    }

    /// An object: its type, its id, and where it is from its left upper corner to its right lower one. The rest is put in from a place on.
    fn object(&self, kind: u8, id: u32, place: [u16; 4], len: usize, parts: &[(usize, Vec<u8>)]) -> Vec<u8> {
        let (own, corners) = match self.version {
            4000.. => (0x28, 0x36),
            3000.. => (0x10, 0x24),
            _ => (0x10, 0x1c),
        };
        let mut out = vec![0; len];
        let mut put = |at: usize, data: &[u8]| out[at..at + data.len()].copy_from_slice(data);
        put(0, &[kind]);
        if self.version < 4000 {
            // Something that no line has.
            put(13, &[1]);
        }
        put(own, &self.long(id));
        for (at, side) in [(corners, &place[..2]), (corners + 6, &place[2..])] {
            put(at, &self.word(side[0]));
            put(at + 3, &[(side[1] >> 8) as u8]);
            put(at + 4, &self.word(side[1] << 8));
        }
        for (at, data) in parts {
            put(*at, data);
        }
        out
    }

    fn with(object: Vec<u8>, lines: &[Vec<u8>]) -> Item {
        [number(object.len() as u32), object, lines.concat()].concat()
    }

    /// A frame with text; it may go on from another one.
    pub(crate) fn frame(&self, kind: u8, id: u32, place: [u16; 4], goes_on: bool, lines: &[Vec<u8>]) -> Item {
        self.filled(kind, id, place, goes_on, 1, lines)
    }

    pub(crate) fn filled(
        &self,
        kind: u8,
        id: u32,
        place: [u16; 4],
        goes_on: bool,
        fill: u32,
        lines: &[Vec<u8>],
    ) -> Item {
        let [at, len, before, color] = match self.version {
            4000.. => [0x43, 0x72, 0x74, 0x18],
            3000.. => [0x39, 0x46, 0x48, 0x0a],
            _ => [0x31, 0x36, 0x38, 0x0a],
        };
        let mut parts = vec![(at, vec![kind]), (len, self.word(0x80).to_vec())];
        parts.push((before, self.long(goes_on.into()).to_vec()));
        if self.version >= 4000 {
            parts.push((color, self.long(fill).to_vec()));
        }
        Maker::with(self.object(3, id, place, 0x80, &parts), lines)
    }

    /// A cell: how many columns and rows more it takes, what it is filled with, and its lines on the right, below, on the left and above.
    pub(crate) fn cell(
        &self,
        id: u32,
        place: [u16; 4],
        more: [u16; 2],
        fill: u32,
        borders: [u16; 4],
        lines: &[Vec<u8>],
    ) -> Item {
        let [at, len, padding, joined, mask] = match self.version {
            4000.. => [0x43, 0x72, 0x68, 0x78, 0x80],
            3000.. => [0x39, 0x46, 0x54, 0x58, 0x5c],
            _ => [0x31, 0x36, 0x44, 0x48, 0x4c],
        };
        let mut sides = 0;
        let mut all = Vec::new();
        for (side, width) in borders.into_iter().enumerate() {
            if width > 0 {
                sides |= 1 << side;
                all.extend([&self.word(width)[..], &[0, 1], &self.long(6)].concat());
            } else {
                // What is there for a side without a line means nothing.
                all.extend([0xeb; 8]);
            }
        }
        let size = 0xa8;
        let mut parts = vec![
            (at, vec![CELL]),
            (padding, [self.word(640), self.word(320)].concat()),
            (joined, more.map(|more| self.word(more)).concat()),
            (mask, vec![sides, 0]),
            (mask + 2, all),
        ];
        parts.push((len, self.word(size as u16).to_vec()));
        if self.version >= 4000 {
            parts.push((0x18, self.long(fill).to_vec()));
        }
        Maker::with(self.object(3, id, place, size, &parts), lines)
    }

    /// A picture: its number, and what is shown of it.
    pub(crate) fn picture(&self, id: u32, place: [u16; 4], number: u16, part: [u32; 4]) -> Item {
        let data = [&self.word(number)[..], &part.map(|side| self.long(side)).concat()].concat();
        Maker::with(self.object(4, id, place, 94, &[(0x42, data)]), &[])
    }

    /// A line that was drawn.
    pub(crate) fn drawing(&self, id: u32) -> Item {
        Maker::with(self.object(5, id, [10, 10, 100, 11], 66, &[]), &[])
    }

    pub(crate) fn block(&self, name: &[u8; 4], data: &[u8]) -> Vec<u8> {
        [&name[..], &self.long(data.len() as u32), data].concat()
    }

    /// A row: its height, how far it is from the left, which one it is, and its cells.
    pub(crate) fn row(&self, row: u16, cells: &[Option<u32>]) -> Vec<u8> {
        let ids: Vec<u8> = cells
            .iter()
            .flat_map(|cell| match cell {
                Some(id) => self.long(*id).to_vec(),
                None => [self.long(0x4000_0000), self.long(0)].concat(),
            })
            .collect();
        let head = [self.long(6400), self.long(3200)].concat();
        let words = [cells.len() as u16, row, 7, ids.len() as u16].map(|word| self.word(word)).concat();
        self.text(&[bytes(0x83, &[head, words, ids].concat())])
    }

    /// A style for paragraphs or for letters.
    pub(crate) fn style(&self, is_paragraph: bool, levels: u32, name: &str, looks: &[Vec<u8>]) -> Vec<u8> {
        let mut head = vec![0xff; 25];
        head[4] = is_paragraph.into();
        head[13..17].copy_from_slice(&self.long(levels));
        [head, short(&letters(name)), short(&[]), short(&looks.concat())].concat()
    }

    pub(crate) fn styles(&self, styles: &[Vec<u8>]) -> Vec<u8> {
        self.block(b"RTAG", &[&self.word(styles.len() as u16)[..], &styles.concat()].concat())
    }

    pub(crate) fn fonts(&self, fonts: &[(u32, &str)]) -> Vec<u8> {
        let all: Vec<u8> =
            fonts.iter().flat_map(|(id, name)| [number(*id), short(&letters(name))].concat()).collect();
        self.block(b"FONT", &[&self.word(fonts.len() as u16)[..], &all].concat())
    }

    /// The pictures: what is in the file of each, and what it is called.
    pub(crate) fn pictures(&self, pictures: &[(&[u8], [u32; 2], &str)]) -> Vec<u8> {
        let mut data = vec![0; 16];
        data.extend(self.word(pictures.len() as u16 + 1));
        for (picture, size, name) in pictures {
            let mut head = vec![0; 120];
            head[98..106].copy_from_slice(&size.map(|side| self.long(side)).concat());
            data.extend(
                [number(120 + picture.len() as u32), head, picture.to_vec(), short(name.as_bytes())].concat(),
            );
        }
        self.block(b"DPIC", &data)
    }

    /// Paper of 200 by 300 points, or lying on its side.
    pub(crate) fn paper(&self, is_wide: bool) -> Vec<u8> {
        let size = [self.long(200 * 320), self.long(300 * 320)].concat();
        let data = [&[0, 0][..], &short(b"Card"), &size, &[0; 21], &self.word(is_wide.into())].concat();
        self.block(b"FRM ", &data)
    }

    /// A file: the number of its first page, its master pages, its pages with the numbers of the master pages that they have, and more
    /// blocks.
    pub(crate) fn file(
        &self,
        first: i32,
        masters: &[Vec<Item>],
        pages: &[([u32; 2], Vec<Item>)],
        more: &[Vec<u8>],
    ) -> Vec<u8> {
        let objects: Vec<&Vec<Item>> = masters.iter().chain(pages.iter().map(|(_, items)| items)).collect();
        let text: Vec<u8> = objects.iter().flat_map(|items| items.concat()).collect();
        let numbers = [&[0; 6][..], &self.long(first as u32), &[0; 26]].concat();
        let count = objects.len() as u32 + 1;
        let is_new = self.version >= 4000;
        let mut sheets = if is_new {
            [self.long(count), self.long(masters.len() as u32)].concat()
        } else {
            [&numbers[..], &self.word(count as u16), &self.word(masters.len() as u16)].concat()
        };
        let none = [0; 2];
        let uses = std::iter::once(none)
            .chain(masters.iter().map(|_| none))
            .chain(pages.iter().map(|(masters, _)| *masters));
        for (page, [left, right]) in uses.enumerate() {
            let count = if page == 0 { 0 } else { objects[page - 1].len() as u32 };
            sheets.extend([count, left, right].map(|number| self.long(number)).concat());
            sheets.extend(vec![0; if is_new { 24 } else { 10 }]);
            if (1..=masters.len()).contains(&page) && self.version >= 3000 {
                sheets.extend(short(b"Master"));
            }
        }
        let mut head = [&b"PAP1"[..], &self.version.to_be_bytes(), &self.version.to_be_bytes()].concat();
        if is_new {
            head.extend(if self.is_big { b"LL" } else { b"BB" });
        }
        let numbers = if is_new { self.block(b"PAGN", &numbers) } else { Vec::new() };
        let blocks = [self.block(b"OBJC", &text), more.concat(), numbers, self.block(b"PAGS", &sheets)];
        [head, blocks.concat()].concat()
    }

    /// Where the text goes on a master page of the paper: it has margins of 40, 16, 24 and 32 points: left, above, right and below.
    pub(crate) fn template(&self) -> Item {
        self.frame(TEMPLATE, 1, MAIN, false, &[])
    }

    /// A file with only some lines, on a page without anything else.
    pub(crate) fn plain(&self, lines: &[Vec<u8>], more: &[Vec<u8>]) -> Vec<u8> {
        let body = self.frame(BODY, 2, MAIN, false, lines);
        let more = [&[self.paper(false)][..], more].concat();
        self.file(1, &[vec![self.template()]], &[([1, 1], vec![body])], &more)
    }
}

/// The frame of the text: 200 points are 250 dots, and 300 are 375.
pub(crate) const MAIN: [u16; 4] = [50, 20, 220, 335];
