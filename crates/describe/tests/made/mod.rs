//! Makes files as DeScribe does.
#![allow(dead_code, reason = "not every test needs all of it")]

/// An inch in the lengths of a file.
pub(crate) const INCH: i32 = 7227;

pub(crate) fn numbers(numbers: &[i32]) -> Vec<u8> {
    numbers.iter().flat_map(|n| n.to_le_bytes()).collect()
}

/// The record of a style: its name, the number of each thing that it says, and where it says what.
#[derive(Clone)]
pub(crate) struct Style(pub Vec<u8>);

impl Style {
    pub(crate) fn new(name: &str) -> Style {
        let mut record = vec![0; 416];
        record[..name.len()].copy_from_slice(name.as_bytes());
        Style(record)
    }

    pub(crate) fn says(mut self, bit: usize) -> Style {
        self.0[302 + bit / 8] |= 1 << (bit % 8);
        self
    }

    pub(crate) fn at(mut self, place: usize, bytes: &[u8]) -> Style {
        self.0[place..place + bytes.len()].copy_from_slice(bytes);
        self
    }

    pub(crate) fn number(self, bit: usize, place: usize, number: i32) -> Style {
        self.says(bit).at(place, &number.to_le_bytes())
    }

    pub(crate) fn font(self, name: &str, size: i32) -> Style {
        let font = self.says(0).at(30, name.as_bytes()).number(1, 62, size).number(2, 66, size);
        font.number(3, 70, size + 200)
    }

    /// Bits of the look: bold, italic and so on.
    pub(crate) fn look(self, bit: usize, flags: u8) -> Style {
        self.says(bit).at(74, &[flags])
    }

    pub(crate) fn below(self, number: i32) -> Style {
        self.at(227, &[0x80]).at(392, &number.to_le_bytes())
    }

    /// Tab stops: where, their kinds and what is before them.
    pub(crate) fn tabs(mut self, tabs: &[(i32, u8, u8)]) -> Style {
        self = self.says(17).at(104, &[tabs.len() as u8]);
        for (at, &(place, kind, leader)) in tabs.iter().enumerate() {
            self = self.at(106 + at, &[kind]).at(126 + at, &[leader]).at(146 + 4 * at, &place.to_le_bytes());
        }
        self
    }

    pub(crate) fn columns(self, count: u8, gap: i32) -> Style {
        self.says(34).says(35).at(253, &[count]).at(255, &gap.to_le_bytes())
    }
}

/// The lowest style, and one that says that letters are bold.
pub(crate) fn styles() -> Vec<Style> {
    vec![Style::new("Text").font("Courier", 1200), Style::new("").look(4, 1)]
}

/// A frame: its number, runs with their stacks of styles, and where it is on each page: left, top, right, bottom.
#[derive(Clone, Default)]
pub(crate) struct Frame {
    pub number: i32,
    pub runs: Vec<(Vec<i32>, Vec<u8>)>,
    pub boxes: Vec<[i32; 4]>,
    /// Other parts, with their kinds and how long each thing in them is.
    pub more: Vec<(u16, i32, Vec<u8>)>,
}

/// Letters as a file has them: `\n` ends a paragraph, `\x0b` a line, `\x0c` a page and `\0` a text; `\t` is a tab.
pub(crate) fn letters(text: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    for &byte in text {
        match byte {
            b'\n' => out.extend([0, 0x80, 0x14]),
            0x0b => out.extend([0, 0xa0, 0x07]),
            0x0c => out.extend([0, 0x80, 0x15]),
            0 => out.extend([0, 0x80, 0x0f]),
            b'\t' => out.extend([0, 0x40, 1]),
            // From here on they are those of Windows.
            0x91..=0x94 => out.extend([0, 0x08, byte]),
            _ => out.push(byte),
        }
    }
    out
}

pub(crate) fn frame(number: i32, runs: &[(&[i32], &[u8])], boxes: &[[i32; 4]]) -> Frame {
    Frame {
        number,
        runs: runs.iter().map(|(stack, text)| (stack.to_vec(), text.to_vec())).collect(),
        boxes: boxes.to_vec(),
        more: Vec::new(),
    }
}

/// A list of parts, the bytes of which begin at `at`, and these bytes.
fn list(parts: &[(u16, i32, Vec<u8>)], at: usize) -> (Vec<u8>, Vec<u8>) {
    let (mut list, mut bytes) = (Vec::new(), Vec::new());
    for (kind, each, data) in parts {
        list.extend(kind.to_le_bytes());
        list.extend(numbers(&[(at + bytes.len()) as i32, data.len() as i32, *each]));
        list.extend([0; 2]);
        bytes.extend(data);
    }
    list.extend([1, 0]);
    list.extend([0; 14]);
    (list, bytes)
}

impl Frame {
    fn bytes(&self, at: usize) -> Vec<u8> {
        let mut text = Vec::new();
        let (mut runs, mut stacks) = (Vec::new(), Vec::new());
        for (stack, run) in &self.runs {
            text.extend(letters(run));
            runs.extend(numbers(&[stack.len() as i32, run.len() as i32]));
            stacks.extend(numbers(stack));
        }
        let mut boxes = Vec::new();
        for (at, [left, top, right, bottom]) in self.boxes.iter().enumerate() {
            boxes.extend(numbers(&[at as i32, *left, -bottom, *right, -top]));
            boxes.extend([0; 76]);
        }
        let mut parts = vec![(9, 0, text), (5, 96, boxes), (6, 8, runs), (7, 4, stacks)];
        parts.extend(self.more.clone());
        let head = 4 + 16 * (parts.len() + 1);
        let (list, bytes) = list(&parts, at + head);
        [numbers(&[self.number]), list, bytes].concat()
    }
}

/// A file on Letter paper: its styles, its frames, and the numbers of those on each page.
pub(crate) fn file(styles: &[Style], frames: &[Frame], pages: &[&[i32]]) -> Vec<u8> {
    let mut about = vec![0; 754];
    about[2..7].copy_from_slice(b"Title");
    about[102..108].copy_from_slice(b"Author");
    let mut on = (Vec::new(), Vec::new());
    for page in pages {
        on.0.extend(numbers(&[on.1.len() as i32 / 4, page.len() as i32]));
        on.1.extend(numbers(page));
    }
    let mut parts = vec![
        (22, 0, about),
        (3, 416, styles.iter().flat_map(|style| style.0.clone()).collect()),
        (4, 0, numbers(&[79497, 61429, 0, 0, 0, 0, 0, 0])),
    ];
    let head = 0x4a + 16 * (parts.len() + frames.len() + 2 + 1);
    let mut at = head + parts.iter().map(|part| part.2.len()).sum::<usize>();
    for frame in frames {
        let bytes = frame.bytes(at);
        at += bytes.len();
        parts.push((5, 0, bytes));
    }
    parts.extend([(6, 8, on.0), (7, 4, on.1)]);
    let (list, bytes) = list(&parts, head);
    let mut file = b"\0\0\x04\0DeScribe  Copyright DeScribe, Inc., 1988, 1989".to_vec();
    file.resize(0x4a, 0);
    [file, list, bytes].concat()
}

/// A file with one frame on one page, an inch from its edges.
pub(crate) fn simple(styles: &[Style], runs: &[(&[i32], &[u8])]) -> Vec<u8> {
    file(styles, &[frame(0, runs, &[MAIN])], &[&[0]])
}

pub(crate) const MAIN: [i32; 4] = [INCH, INCH, 54202, 72270];
