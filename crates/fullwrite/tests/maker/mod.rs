//! Makes files of FullWrite, part by part.

/// Numbers in a row, each of two bytes.
pub(crate) fn words(numbers: &[u16]) -> Vec<u8> {
    numbers.iter().flat_map(|number| number.to_be_bytes()).collect()
}

/// Numbers with 16 bits behind the point, each of four bytes.
pub(crate) fn fixed(numbers: &[i32]) -> Vec<u8> {
    numbers.iter().flat_map(|number| (number << 16).to_be_bytes()).collect()
}

/// Puts bytes in something at a place.
pub(crate) fn with(mut data: Vec<u8>, at: usize, bytes: &[u8]) -> Vec<u8> {
    data[at..at + bytes.len()].copy_from_slice(bytes);
    data
}

/// A line, with the looks and the font, size and spacing at its start.
pub(crate) fn line(state: Option<u32>, look: Option<(u16, u16, i32)>, text: &[u8]) -> Vec<u8> {
    let bits = u16::from(state.is_some()) << 5 | u16::from(look.is_some()) << 4;
    let mut line = match u8::try_from(text.len()) {
        Ok(len) if len < 0xff => [&bits.to_be_bytes()[..], &[len]].concat(),
        _ => words(&[bits | 0x8000, text.len() as u16]),
    };
    line.extend(state.into_iter().flat_map(u32::to_be_bytes));
    if let Some((font, size, spacing)) = look {
        line.extend(words(&[font, size]));
        line.extend(spacing.to_be_bytes());
    }
    line.extend(text);
    line
}

/// Lines of letters and signs only, with what ends them.
pub(crate) fn lines(texts: &[&[u8]]) -> Vec<u8> {
    let mut all: Vec<u8> = texts.iter().flat_map(|text| line(None, None, text)).collect();
    all.extend(b"\0\0\xff\0\x01\0");
    all
}

/// A ruler: the width of its column, the edges of the text, that of the first line, and tab stops with their leaders and kinds.
pub(crate) fn ruler(width: u16, [left, right, first]: [i32; 3], tabs: &[(i32, u8, u8)]) -> Vec<u8> {
    let mut ruler = words(&[0, 0, 0, 0, width]);
    ruler.extend(fixed(&[left, right, first]));
    ruler.extend(words(&[tabs.len() as u16]));
    for &(place, leader, kind) in tabs {
        ruler.extend(fixed(&[place, 0]));
        ruler.extend([0, b'.', 0, leader, kind, 0]);
    }
    [(ruler.len() as u32).to_be_bytes().to_vec(), ruler].concat()
}

/// How columns stand, by their edges.
pub(crate) fn columns(edges: &[[i32; 2]]) -> Vec<u8> {
    let mut columns = words(&[0, 0, 1, 0, 468, 0, edges.len() as u16, 0, 0, 0, 0, 0]);
    for edges in edges {
        columns.extend(fixed(edges));
        columns.extend([0, 0]);
    }
    [(columns.len() as u32).to_be_bytes().to_vec(), columns].concat()
}

/// The parts of a file, as far as it is made.
pub(crate) struct Maker {
    pieces: Vec<Vec<u8>>,
    /// The kind of each thing, the number of the next one, and what it is.
    pub(crate) items: Vec<(u8, u16, Vec<u8>)>,
    /// What the document says of itself.
    pub(crate) about: Vec<u8>,
    chapters: Vec<usize>,
}

impl Default for Maker {
    fn default() -> Maker {
        let about = with(vec![0; 0x122], 0xfa, &fixed(&[792, 612]));
        let about = with(about, 0x112, &fixed(&[36, 72, 756, 540]));
        Maker { pieces: Vec::new(), items: Vec::new(), about, chapters: Vec::new() }
    }
}

impl Maker {
    /// Adds a thing, and gives its number.
    pub(crate) fn item(&mut self, kind: u8, data: &[u8]) -> u16 {
        self.items.push((kind, 0, data.to_vec()));
        self.items.len() as u16
    }

    /// Adds a thing that has a piece of its own.
    pub(crate) fn with_piece(&mut self, kind: u8, data: Vec<u8>, piece: Vec<u8>) -> u16 {
        let numbers = words(&[self.pieces.len() as u16, self.items.len() as u16 + 1]);
        self.pieces.push(piece);
        self.item(kind, &with(data, 34, &numbers))
    }

    /// Adds a thing of 73 bytes with a text, such as a header or a note.
    pub(crate) fn text(&mut self, kind: u8, texts: &[&[u8]]) -> u16 {
        self.with_piece(kind, vec![0; 73], [vec![0; 98], lines(texts)].concat())
    }

    /// Adds a picture with its size.
    pub(crate) fn picture(&mut self, width: u16, height: u16) -> u16 {
        let picture = words(&[12, 0, 0, height, width, 0x1101]);
        let len = (picture.len() as u32).to_be_bytes();
        let data = with(vec![0; 74], 44, &words(&[0, 0, height, width]));
        self.with_piece(0x15, data, [&[0; 96][..], &len, &picture].concat())
    }

    /// Adds a variable of a kind, and the use of it that a text names.
    pub(crate) fn variable(&mut self, kind: u8) -> u16 {
        let data = with(vec![0; 78], 44, &[kind]);
        let variable = self.with_piece(0x18, data, [vec![0; 98], lines(&[])].concat());
        self.item(0x1e, &words(&[variable]))
    }

    /// Adds a chapter: how its columns stand, its number, its first page and how many pages it has, and its lines. The chapters are in
    /// the order in which they are added.
    pub(crate) fn chapter(&mut self, columns: u16, [number, first, pages]: [u16; 3], lines: &[u8]) -> u16 {
        let data = with(vec![0; 191], 44, &words(&[36, 18, columns]));
        let data = with(data, 76, &words(&[number, first, 0, pages]));
        let own = self.with_piece(0x0a, data, [&[0; 32][..], lines].concat());
        if let Some(&last) = self.chapters.last() {
            self.items[last].1 = own;
        }
        self.chapters.push(usize::from(own) - 1);
        own
    }

    /// The file. Each piece is in two blocks; the second ones are all behind the first ones.
    pub(crate) fn file(&self) -> Vec<u8> {
        let mut list = words(&[self.items.len() as u16 + 1, 0, 0]);
        let mut data = Vec::new();
        for (kind, next, item) in &self.items {
            // A thing that has nothing is a number that is free.
            if item.is_empty() {
                list.push(0);
                continue;
            }
            list.extend([1, *kind]);
            list.extend(words(&[*next, 0]));
            data.extend(item);
        }
        let mut pieces = self.pieces.clone();
        let special = pieces.len() as u16;
        pieces.extend([self.about.clone(), list, data]);
        let count = pieces.len() as u16;
        let (mut file, mut blocks, mut table) = (Vec::new(), Vec::new(), Vec::new());
        for half in 0..2 {
            for (at, piece) in (0..).zip(&pieces) {
                let next = if half == 0 { at + count } else { 0xfffe };
                blocks.extend((file.len() as u32).to_be_bytes());
                blocks.extend(words(&[next, 0, 0]));
                let (first, second) = piece.split_at(piece.len() / 2);
                file.extend(if half == 0 { first } else { second });
            }
        }
        for piece in 0..count {
            table.extend(words(&[piece, 0xfffe]));
            table.resize(table.len() + 18, 0);
        }
        let places = [file.len() + blocks.len(), table.len(), file.len(), blocks.len()];
        let mut end = vec![0; 114];
        end.extend(places.iter().flat_map(|&place| (place as u32).to_be_bytes()));
        end.extend(words(&[special, special + 1, special + 2, 0, 0, 0, 1, 0, 1, 0, 1]));
        [file, blocks, table, end].concat()
    }
}
