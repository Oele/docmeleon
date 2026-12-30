//! Files of JustWrite, made here.

#![allow(dead_code, reason = "not every test needs all of it")]

/// Kinds of blocks.
pub(crate) const RECORD: [u8; 2] = [1, 1];
pub(crate) const TABLE: [u8; 2] = [1, 9];
pub(crate) const PICTURE: [u8; 2] = [1, 10];
pub(crate) const FONTS: [u8; 2] = [2, 0];
pub(crate) const PAGES: [u8; 2] = [2, 1];
pub(crate) const OBJECTS: [u8; 2] = [3, 1];
pub(crate) const FORMATS: [u8; 2] = [5, 1];
pub(crate) const TEXT: [u8; 2] = [6, 1];

/// Codes.
pub(crate) const FRAME: u8 = 0x06;
pub(crate) const FIELD: u8 = 0x0c;
pub(crate) const LINE: u8 = 0x0e;
pub(crate) const PAGE: u8 = 0x10;
pub(crate) const SECTION: u8 = 0x15;
pub(crate) const BOLD: u8 = 0x22;
pub(crate) const ITALIC: u8 = 0x23;
pub(crate) const UNDERLINE: u8 = 0x24;
pub(crate) const FONT: u8 = 0x25;
pub(crate) const SIZE: u8 = 0x26;
pub(crate) const COLOR: u8 = 0x28;
pub(crate) const TAB: u8 = 0x2a;
pub(crate) const STAMP: u8 = 0x30;
pub(crate) const FORMAT: u8 = 0x40;

/// The check boxes that nearly all paragraphs have.
pub(crate) const USUAL: u8 = 0x18;

pub(crate) fn words(words: &[u16]) -> Vec<u8> {
    words.iter().flat_map(|word| word.to_le_bytes()).collect()
}

/// A block before it is in a file.
#[derive(Clone, Debug)]
pub(crate) struct Block {
    pub(crate) kind: [u8; 2],
    pub(crate) owner: u16,
    pub(crate) number: u16,
    pub(crate) data: Vec<u8>,
    pub(crate) has_strings: bool,
}

pub(crate) fn block(kind: [u8; 2], owner: u16, number: u16, data: Vec<u8>) -> Block {
    Block { kind, owner, number, data, has_strings: false }
}

fn runs(data: &[u8]) -> Vec<u8> {
    let run = |bytes: &[u8]| match (bytes[0], bytes.len()) {
        (0xee, 1) => vec![0xee, 0],
        (byte, len @ (1..4)) if byte != 0xee => vec![byte; len],
        (byte, len) if len < 128 => vec![0xee, len as u8, byte],
        (byte, len) => vec![0xee, len as u8 | 0x80, (len >> 7) as u8 | 0x80, (len >> 14) as u8, byte],
    };
    data.chunk_by(|a, b| a == b).flat_map(run).collect()
}

/// Letters only, with the table that the reader makes meanwhile.
fn strings(data: &[u8]) -> Vec<u8> {
    let (mut out, mut bits, mut held) = (Vec::new(), 0u32, 0);
    let (mut entries, mut count) = (258, 9);
    let mut is_first = true;
    for &byte in data {
        bits = bits << count | u32::from(byte);
        held += count;
        while held >= 8 {
            held -= 8;
            out.push((bits >> held) as u8);
            bits &= (1 << held) - 1;
        }
        entries += usize::from(!is_first);
        is_first = entries == 8192;
        (entries, count) = match entries {
            8192 => (258, 9),
            _ => (entries, if entries >= 1 << count { count + 1 } else { count }),
        };
    }
    out.push((bits << (8 - held)) as u8);
    out
}

/// A file with these blocks, whose main text is in the document with this number.
pub(crate) fn file(main: u16, blocks: &[Block]) -> Vec<u8> {
    let mut out = b"FFFFIIII\x08\0\0\0\x1d\0\0\0\x01\0\x01\x01".to_vec();
    out.extend(words(&[main, 12_240, 15_840]));
    let person = |name: &[u8], date: [u8; 8]| [name, &vec![0; 32 - name.len()], &date].concat();
    out.extend(person(b"Ann Example", [0xc7, 7, 11, 26, 2, 22, 5, 11]));
    out.extend(person(b"Ann Example", [0xc9, 7, 4, 2, 5, 8, 20, 31]));
    out.resize(0x200, 0);
    let end = Block { kind: [0, 0], owner: 0, number: 0, data: Vec::new(), has_strings: false };
    for block in blocks.iter().chain([&end]) {
        let packed = if block.has_strings { strings(&block.data) } else { runs(&block.data) };
        let next = if block.kind == [0, 0] { 0 } else { (out.len() + 20 + packed.len()) as u32 };
        out.extend([0x5a, 0xfe, 0xf0, 0x0d]);
        out.extend(next.to_le_bytes());
        out.extend(block.kind);
        out.extend(words(&[block.owner, if block.has_strings { 0x4000 } else { 0x8000 }, block.number]));
        out.extend((block.data.len() as u32).to_le_bytes());
        out.extend(packed);
    }
    out
}

/// The fonts, by their character sets and names.
pub(crate) fn fonts(fonts: &[(u8, &[u8])]) -> Block {
    let one = |(set, name): &(u8, &[u8])| {
        let mut one = vec![0, 0, 0, 0, 2, *set, 0, 1, 0];
        one.extend(*name);
        one.resize(40, 0);
        one
    };
    block(FONTS, 1, 1, fonts.iter().flat_map(one).collect())
}

/// A text with codes.
#[derive(Clone, Debug, Default)]
pub(crate) struct Words {
    letters: Vec<u8>,
    codes: Vec<(usize, u8, u16)>,
}

impl Words {
    /// A text that begins in this section with a paragraph of this format.
    pub(crate) fn new(section: u16, format: u16) -> Words {
        Words::default().on(SECTION, section).on(FORMAT, format)
    }

    pub(crate) fn on(mut self, code: u8, value: u16) -> Words {
        self.codes.push((self.letters.len(), code, value));
        self
    }

    pub(crate) fn say(mut self, letters: &[u8]) -> Words {
        self.letters.extend(letters);
        self
    }

    /// The end of a paragraph, and the format of the next.
    pub(crate) fn end(self, format: u16) -> Words {
        self.on(FORMAT, format).say(b"\r")
    }

    pub(crate) fn tab(self) -> Words {
        self.on(TAB, 0).say(b"\t")
    }

    /// Something that has only a place in the text.
    pub(crate) fn thing(self, code: u8, value: u16) -> Words {
        self.on(code, value).say(b"\x05")
    }

    fn codes(&self) -> Vec<u8> {
        let mut out = vec![0, 0xaa, 0, 0];
        let end = (self.letters.len(), FORMAT, 1);
        let all: Vec<_> = self.codes.iter().copied().chain([end]).collect();
        for (at, &(from, code, value)) in all.iter().enumerate() {
            let count = all.get(at + 1).map_or(1, |next| next.0 - from);
            let [low, high] = value.to_le_bytes();
            // One code can count to 255; behind another there is one that only counts.
            let own = if count > 255 { 0 } else { count as u8 };
            out.extend([code, own, low, high]);
            if count > 255 {
                let [low, high] = (count as u16).to_le_bytes();
                out.extend([0, 0xaa, low, high]);
            }
        }
        out
    }
}

/// A document in a file.
#[derive(Clone, Debug)]
pub(crate) struct Doc {
    pub(crate) id: u16,
    pub(crate) kind: u16,
    /// Width, height, where the header and the footer are, and the margins: left, top, right and bottom.
    pub(crate) paper: [u16; 8],
    pub(crate) objects: Vec<(u16, Vec<u8>)>,
    pub(crate) formats: Vec<(u16, Vec<u8>)>,
    /// Pages: the number of each and of the next, where its text begins, and which list of frames it has.
    pub(crate) pages: Vec<[u16; 4]>,
    pub(crate) text: Words,
    /// How long the pieces of the text are.
    pub(crate) piece: usize,
}

pub(crate) const LETTER: [u16; 8] = [12_240, 15_840, 720, 720, 1440, 1440, 1440, 1440];

impl Doc {
    /// A document with one plain section, the usual outline and one plain format, each with the number 1 (2 for the outline).
    pub(crate) fn new(id: u16, text: Words) -> Doc {
        Doc {
            id,
            kind: 1,
            paper: LETTER,
            objects: vec![(1, section(0x1f8, 0, 9, 1, 2, [0, 0])), (2, usual_outline())],
            formats: vec![(1, format(USUAL, [0; 3], [0, 0, 2], &[]))],
            pages: Vec::new(),
            text,
            piece: 4080,
        }
    }

    pub(crate) fn blocks(&self) -> Vec<Block> {
        let id = self.id;
        let mut record = words(&self.paper);
        record.resize(0x2c, 0);
        record.extend(words(&[self.kind]));
        for kind in [PAGES, OBJECTS, FORMATS, TEXT] {
            record.extend(kind);
            record.extend(words(&[id]));
        }
        record.resize(450, 0);
        let mut out = vec![block(RECORD, id, 1, record)];
        let all = |kind, all: &[(u16, Vec<u8>)]| {
            all.iter().map(|(number, data)| block(kind, id, *number, data.clone())).collect::<Vec<_>>()
        };
        out.extend(all(OBJECTS, &self.objects));
        out.extend(all(FORMATS, &self.formats));
        for [number, next, start, list] in &self.pages {
            let mut page = vec![0; 57];
            (page[0], page[14], page[11]) = (*next, *start, *list);
            out.push(block(PAGES, id, *number, words(&page)));
        }
        // The list of the pieces, and these behind it.
        let codes = self.text.codes();
        let letters: Vec<&[u8]> = self.text.letters.chunks(self.piece).collect();
        let pieces: Vec<&[u8]> = codes.chunks(1020).collect();
        let list_len = 10 + 10 * letters.len();
        let mut list = words(&[0, 10, letters.len() as u16, list_len as u16, pieces.len() as u16]);
        for (at, piece) in letters.iter().enumerate() {
            list.extend(words(&[at as u16 + 2, 4080, piece.len() as u16, 0, 0]));
        }
        let first = letters.len() as u16 + 2;
        for (at, piece) in pieces.iter().enumerate() {
            list.extend(words(&[at as u16 + first, 255, piece.len() as u16 / 4, 0, 0]));
        }
        out.push(block(TEXT, id, 1, list));
        for (at, piece) in letters.iter().chain(&pieces).enumerate() {
            out.push(block(TEXT, id, at as u16 + 2, piece.to_vec()));
        }
        out
    }
}

/// How a paragraph stands: its bits, its left edge, first line and right edge, the room above, below and from line to line, and
/// its tab stops.
pub(crate) fn format(bits: u8, indents: [i16; 3], halves: [u8; 3], stops: &[u16]) -> Vec<u8> {
    let mut out = vec![6, 0xff, bits, 0];
    out.extend(indents.iter().flat_map(|indent| indent.to_le_bytes()));
    out.extend(halves);
    out.push(stops.len() as u8);
    out.extend(words(stops));
    out.resize(78, 0);
    out
}

/// A section: its bits, the room between its columns, the kind and the first of the numbers of its pages, its outline, and its header
/// and footer or 0.
pub(crate) fn section(bits: u16, gap: u16, kind: u16, first: u16, outline: u16, bands: [u16; 2]) -> Vec<u8> {
    let mut out = [vec![0x0a, 0xff, 0, 0], words(&[bits, gap, kind, first, outline])].concat();
    for band in bands {
        let [low, high] = band.to_le_bytes();
        out.extend(if band == 0 { [0; 4] } else { [1, 1, low, high] });
    }
    out
}

/// A level: its size with looks, font, left and right edge, kind, room and sign.
pub(crate) type Level = (u16, u8, u16, u16, u16, u8, u8);

pub(crate) fn outline(levels: &[Level]) -> Vec<u8> {
    let mut out = vec![0x0b, 0xff];
    for (size, font, left, right, kind, room, sign) in levels {
        out.extend(words(&[*size]));
        out.push(*font);
        out.extend(words(&[*left, *right, *kind]));
        out.extend([*room, 0, *sign, 0]);
    }
    out
}

/// The outline that all documents have at first.
pub(crate) fn usual_outline() -> Vec<u8> {
    let rooms = [3, 1, 2, 1, 2, 1, 3];
    let level = |at: usize| (120, 0, [0, 720, 360, 360, 360, 360, 360][at], 0, at as u16, rooms[at], 0);
    outline(&[0, 1, 2, 3, 4, 5, 6].map(level))
}

/// A frame with what has this kind and number in it, at this place.
pub(crate) fn frame(kind: u8, id: u16, [x, y]: [u16; 2]) -> Vec<u8> {
    let at = if kind == 1 { 8 } else { kind };
    let mut out = [vec![0x0c, 0xff, 1, kind], words(&[id, 1000, 500, 0x3c, at.into(), x, y])].concat();
    out.resize(24, 0);
    out
}

/// The frames of a page.
pub(crate) fn frames(numbers: &[u16]) -> Vec<u8> {
    let mut out = vec![7, 0xff];
    out.extend(words(&[numbers.len() as u16]));
    for number in numbers {
        out.extend(words(&[0, 0, 0, 0, 0, 0, 0, 0, *number, 1]));
    }
    out
}

/// The names of the fields of a database.
pub(crate) fn names(names: &[&[u8]]) -> Vec<u8> {
    let mut out = vec![4, 0xff];
    out.extend(b"C:\\DATA");
    out.resize(0x196, 0);
    for name in names {
        out.extend(*name);
        out.push(0);
    }
    out
}

/// A picture: how large it is with the room around it, that room, and its bytes.
pub(crate) fn picture(id: u16, size: [u16; 2], room: [u16; 4], data: &[u8]) -> Vec<Block> {
    let mut record = words(&[size, [room[0], room[1]], [room[2], room[3]]].concat());
    record.resize(79, 0);
    let data = Block { has_strings: true, ..block(PICTURE, id, 3, data.to_vec()) };
    vec![block(PICTURE, id, 1, record), data]
}

/// A cell: the bits of its alignment, and its text.
pub(crate) type Cell<'a> = (u8, &'a [u8]);

/// A table: the right edges of its columns, the first of which is not shown, and its rows with where each ends.
pub(crate) fn table(id: u16, edges: &[u16], rows: &[(u16, &[Cell<'_>])]) -> Vec<Block> {
    let mut record = words(&[0, 0, edges.len() as u16, rows.len() as u16 + 1, 0, 0, 0, 0, 0, 0, 5, 6]);
    record.resize(119, 0);
    let columns = edges.iter().flat_map(|edge| words(&[*edge, 72, 72, 0])).collect();
    let mut places = words(&[400, 0, 0, 0, 0, 0, 0, 0]);
    let mut out = vec![block(TABLE, id, 1, record), block(TABLE, id, 5, columns)];
    for (at, (bottom, cells)) in rows.iter().enumerate() {
        let number = 10 + 2 * at as u16;
        places.extend(words(&[*bottom, 235, 1, 1, 72, 72, number, number + 1]));
        let mut looks = vec![0; 25];
        for (align, _) in *cells {
            let mut look = vec![0; 25];
            look[12..16].copy_from_slice(&[0x64, 0x10, 1, 1]);
            look[16..19].copy_from_slice(&[0x20 | align, 0x55, 0x10]);
            looks.extend(look);
        }
        let lens = cells.iter().map(|cell| cell.1.len() as u16 + 1);
        let mut texts = words(&[cells.len() as u16].into_iter().chain(lens).collect::<Vec<_>>());
        for (_, text) in *cells {
            texts.extend(*text);
            texts.push(0);
        }
        out.extend([block(TABLE, id, number, looks), block(TABLE, id, number + 1, texts)]);
    }
    out.push(block(TABLE, id, 6, places));
    out
}

/// The fonts of most files here: the usual one, another, one with signs and one with Russian letters.
pub(crate) fn some_fonts() -> Block {
    fonts(&[(0, b"Tms Rmn"), (0, b"Helv"), (2, b"Wingdings"), (0xcc, b"Arial Cyr")])
}

/// A file with these documents, the first of which is the main text.
pub(crate) fn of(docs: &[&Doc], others: &[Block]) -> Vec<u8> {
    let mut blocks = vec![some_fonts()];
    blocks.extend(docs.iter().flat_map(|doc| doc.blocks()));
    blocks.extend(others.iter().cloned());
    file(docs[0].id, &blocks)
}
