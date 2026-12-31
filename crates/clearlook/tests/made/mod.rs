//! Files of Clearlook, made here.

#![allow(dead_code, reason = "not every test needs all of it")]

/// Something said of the letters from a place on: where, what, and how much.
pub(crate) type Mark = (i32, u8, u32);

/// What most texts begin with: the first font at 12 points, not bold.
pub(crate) const START: [Mark; 3] = [(0, 0x00, 0), (0, 0x03, 1200), (0, 0x04, 0x55)];

fn put(bytes: &mut [u8], at: usize, value: impl Into<i64>) {
    bytes[at..at + 4].copy_from_slice(&(value.into() as u32).to_le_bytes());
}

fn count(n: usize) -> Vec<u8> {
    (n as u32).to_le_bytes().to_vec()
}

fn name(name: &str) -> Vec<u8> {
    let mut bytes = name.as_bytes().to_vec();
    bytes.resize(32, 0);
    bytes
}

#[derive(Clone)]
pub(crate) struct Cell {
    pub left: i32,
    pub width: i32,
    pub columns: u8,
    pub gap: i32,
    pub room: [i32; 4],
    pub shade: u8,
    pub line: u16,
    pub outside: u8,
    pub texts: Vec<(Vec<u8>, Vec<Mark>)>,
}

impl Cell {
    pub(crate) fn new(text: &[u8], marks: &[Mark]) -> Cell {
        Cell {
            left: 0,
            width: 9000,
            columns: 1,
            gap: 0,
            room: [60; 4],
            shade: 0,
            line: 0,
            outside: 0,
            texts: vec![(text.to_vec(), [&START, marks].concat())],
        }
    }

    pub(crate) fn wide(self, left: i32, width: i32) -> Cell {
        Cell { left, width, ..self }
    }

    fn bytes(&self) -> Vec<u8> {
        let mut head = vec![0; 128];
        head[..6].copy_from_slice(&[0xbe, 0xbe, 0x80, 0, 0, 0]);
        head[0x11] = self.shade;
        head[0x15] = self.columns - 1;
        put(&mut head, 0x16, self.width);
        for (n, room) in self.room.into_iter().enumerate() {
            put(&mut head, 0x1e + 4 * n, room);
        }
        put(&mut head, 0x2e, self.gap);
        put(&mut head, 0x32, self.left);
        head[0x3e..0x40].copy_from_slice(&self.line.to_le_bytes());
        head[0x45] = self.outside;
        head.extend(count(self.texts.len()));
        for (letters, marks) in &self.texts {
            head.extend(count(letters.len()));
            head.extend(letters);
            head.extend(count(marks.len()));
            for (at, kind, value) in marks {
                head.extend(at.to_le_bytes());
                head.extend(&value.to_le_bytes()[..3]);
                head.push(*kind);
            }
        }
        head
    }
}

#[derive(Clone)]
pub(crate) struct Area {
    /// From the left, from the top, how wide and how high.
    pub place: [i32; 4],
    /// On every which page, from which to which.
    pub pages: (u8, i32, i32),
    pub shade: u8,
    /// How thick the border is, of how many lines, and how thick the first is.
    pub border: (i32, u8, u16),
    pub rows: Vec<Vec<Cell>>,
    pub areas: Vec<Area>,
}

impl Area {
    /// That of the text, with each cell in a row of its own.
    pub(crate) fn text(cells: &[Cell]) -> Area {
        Area {
            place: [0, 0, 9120, 13_000],
            pages: (1, -1, -1),
            shade: 0,
            border: (0, 0, 0),
            rows: cells.iter().map(|cell| vec![cell.clone()]).collect(),
            areas: Vec::new(),
        }
    }

    /// One in it.
    pub(crate) fn inner(place: [i32; 4], pages: (u8, i32, i32), cells: &[Cell]) -> Area {
        Area { place, pages, ..Area::text(cells) }
    }

    fn bytes(&self, fonts: Option<&[u8]>) -> Vec<u8> {
        let mut head = vec![0; 128];
        let (step, from, to) = self.pages;
        head[..4].copy_from_slice(&[0x40, 0, 2, step]);
        put(&mut head, 4, from);
        put(&mut head, 8, to);
        let [x, y, width, height] = self.place;
        for (at, value) in [(0xc, width), (0x10, height), (0x14, x), (0x18, y)] {
            put(&mut head, at, value);
        }
        head[0x1c] = self.shade;
        let (border, lines, line) = self.border;
        head[0x40..0x42].copy_from_slice(&line.to_le_bytes());
        put(&mut head, 0x68, border);
        head[0x70] = lines;
        head.extend(fonts.unwrap_or_default());
        head.extend(count(self.rows.len()));
        for row in &self.rows {
            head.extend(count(row.len()));
            head.extend(row.iter().flat_map(Cell::bytes));
        }
        head.extend(count(self.areas.len()));
        head.extend(self.areas.iter().flat_map(|area| area.bytes(fonts)));
        head
    }
}

/// A style: its number, its name, and numbers of two bytes with their places.
pub(crate) type Style = (u32, &'static str, Vec<(usize, u16)>);

#[derive(Clone)]
pub(crate) struct Clearlook {
    /// How wide and high the paper is, and its margins: left, top, right, bottom.
    pub paper: [i32; 6],
    pub first_page: u16,
    pub is_german: bool,
    /// The number of the day on which it was made.
    pub day: i32,
    pub fonts: Vec<&'static str>,
    pub styles: Vec<Style>,
    pub pictures: Vec<(u32, Vec<u8>)>,
    pub areas: Vec<Area>,
}

impl Clearlook {
    pub(crate) fn new(areas: &[Area]) -> Clearlook {
        Clearlook {
            paper: [12_240, 15_840, 1440, 1440, 1440, 1440],
            first_page: 1,
            is_german: false,
            day: 728_169,
            fonts: vec!["Times New Roman", "Helvetica"],
            styles: Vec::new(),
            pictures: Vec::new(),
            areas: areas.to_vec(),
        }
    }

    fn head(&self) -> Vec<u8> {
        let mut head = vec![0; 0x176];
        head[..8].copy_from_slice(&[0xce, 0xce, 0xf6, 0, 100, 0, 1, 0]);
        for (n, side) in self.paper.into_iter().enumerate() {
            put(&mut head, 0xc + 4 * n, side);
        }
        head[0x2c..0x2e].copy_from_slice(&self.first_page.to_le_bytes());
        head[0x2e] = if self.is_german { 4 } else { 0 };
        put(&mut head, 0x52, self.day);
        head
    }

    fn fonts(&self) -> Vec<u8> {
        let font =
            |(n, font): (usize, &&str)| [(2 * n as u16 + 1).to_le_bytes().to_vec(), name(font)].concat();
        [count(self.fonts.len()), self.fonts.iter().enumerate().flat_map(font).collect()].concat()
    }

    pub(crate) fn bytes(&self) -> Vec<u8> {
        let mut bytes = [self.head(), self.fonts(), count(self.styles.len())].concat();
        for (number, called, says) in &self.styles {
            let mut face = vec![0; 56];
            // On these it is silent.
            face[8..16].fill(0xff);
            face[0x1c..0x1e].fill(0xff);
            for (place, entry) in [(4, 1), (0x1e, 1), (0x20, 1), (0x22, 1)].iter().chain(says) {
                face[*place..place + 2].copy_from_slice(&u16::to_le_bytes(*entry));
            }
            bytes.extend([count(96), count(*number as usize), name(called), face].concat());
        }
        bytes.extend(count(self.pictures.len()));
        bytes.extend(self.pictures.iter().flat_map(|(number, _)| number.to_le_bytes()));
        for (_, picture) in &self.pictures {
            bytes.extend([count(picture.len()), picture.clone()].concat());
        }
        let mut printer = vec![0; 100];
        put(&mut printer, 14, 3);
        bytes.extend(printer);
        bytes.extend(b"ABC");
        bytes.extend(self.areas.iter().flat_map(|area| area.bytes(None)));
        bytes
    }

    /// The same as the oldest files are, with the fonts in the areas.
    pub(crate) fn old_bytes(&self) -> Vec<u8> {
        let mut bytes = self.head();
        bytes.extend([0xee; 58]);
        bytes.extend(self.areas.iter().flat_map(|area| area.bytes(Some(&self.fonts()))));
        bytes
    }
}

/// A document with this text in one cell.
pub(crate) fn file(text: &[u8], marks: &[Mark]) -> Vec<u8> {
    Clearlook::new(&[Area::text(&[Cell::new(text, marks)])]).bytes()
}

/// A bitmap of OS/2, 8 dots wide and 2 high, whose rows are at a place counted from `before` its start.
pub(crate) fn bitmap(before: usize) -> Vec<u8> {
    let mut bytes = b"BM".to_vec();
    bytes.extend(count(40));
    bytes.extend([0; 4]);
    bytes.extend(count(before + 34));
    bytes.extend([12, 0, 0, 0, 8, 0, 2, 0, 1, 0, 1, 0]);
    // Two colours, two bytes that nobody needs, and the rows.
    bytes.extend([0, 0, 0, 255, 255, 255, 0xee, 0xee]);
    bytes.extend([0xf0, 0, 0, 0, 0x0f, 0, 0, 0]);
    bytes
}
