//! Files of Framework, made here.

#![allow(dead_code, reason = "not every test needs all of it")]

pub(crate) const TEXT: u8 = 0x00;
pub(crate) const GRAPH: u8 = 0x02;
pub(crate) const FRAMES: u8 = 0x0a;
pub(crate) const OUTLINE: u8 = 0x0c;
/// A version of Framework II, and one of Framework IV.
pub(crate) const EARLY: u16 = 0x7e;
pub(crate) const LATER: u16 = 0x162;

/// The code with which a paragraph begins: between which columns it is, its bits, and how far tab stops are apart, which only later
/// versions say.
pub(crate) fn ruler(version: u16, left: u8, right: u8, bits: u8, tab: u8) -> Vec<u8> {
    let mut code = vec![0, 0x81, left, right, bits];
    if version == LATER {
        code.push(tab);
    }
    code.push(0);
    code
}

/// A value in the list of options of a frame.
#[derive(Clone, Debug)]
pub(crate) enum Value {
    Number(u16),
    Text(Vec<u8>),
}

/// A cell: whether it is one for a number, what it shows, its formula, and along which edge it is.
#[derive(Clone, Debug, Default)]
pub(crate) struct Cell {
    pub(crate) is_number: bool,
    pub(crate) text: Vec<u8>,
    pub(crate) formula: Vec<u8>,
    pub(crate) edge: u8,
}

#[derive(Clone, Debug)]
pub(crate) enum Content {
    /// The ruler of the first paragraph, and the text.
    Text(Vec<u8>, Vec<u8>),
    Frames(Vec<Frame>),
    Sheet {
        widths: Vec<u16>,
        is_database: bool,
        rows: Vec<Vec<Option<Cell>>>,
    },
}

#[derive(Clone, Debug)]
pub(crate) struct Frame {
    pub(crate) kind: u8,
    pub(crate) label: Vec<u8>,
    pub(crate) program: Vec<u8>,
    pub(crate) options: Vec<(u16, Value)>,
    pub(crate) content: Content,
}

/// A frame with text.
pub(crate) fn text(label: &[u8], ruler: &[u8], text: &[u8]) -> Frame {
    let content = Content::Text(ruler.to_vec(), text.to_vec());
    Frame { kind: TEXT, label: label.to_vec(), program: Vec::new(), options: Vec::new(), content }
}

/// A frame with frames.
pub(crate) fn outline(label: &[u8], frames: Vec<Frame>) -> Frame {
    Frame { kind: OUTLINE, content: Content::Frames(frames), ..text(label, b"", b"") }
}

/// A spreadsheet or a database.
pub(crate) fn sheet(label: &[u8], widths: &[u16], is_database: bool, rows: Vec<Vec<Option<Cell>>>) -> Frame {
    let content = Content::Sheet { widths: widths.to_vec(), is_database, rows };
    Frame { kind: 0x0e, content, ..text(label, b"", b"") }
}

impl Frame {
    pub(crate) fn options(self, options: &[(u16, Value)]) -> Frame {
        Frame { options: options.to_vec(), ..self }
    }
}

pub(crate) fn number(key: u16, value: u16) -> (u16, Value) {
    (key, Value::Number(value))
}

pub(crate) fn string(key: u16, value: &[u8]) -> (u16, Value) {
    (key, Value::Text(value.to_vec()))
}

/// Cells with words.
pub(crate) fn words(words: &[&str]) -> Vec<Option<Cell>> {
    words.iter().map(|word| Some(Cell { text: word.as_bytes().to_vec(), ..Cell::default() })).collect()
}

/// A cell with a number.
pub(crate) fn amount(text: &str, formula: &str, edge: u8) -> Option<Cell> {
    Some(Cell { is_number: true, text: text.into(), formula: formula.into(), edge })
}

fn list(numbers: &[u16]) -> Vec<u8> {
    numbers.iter().flat_map(|number| number.to_le_bytes()).collect()
}

struct Maker {
    version: u16,
    blocks: Vec<Vec<u8>>,
}

impl Maker {
    /// Room for a block, and its number.
    fn room(&mut self) -> (usize, u16) {
        self.blocks.push(Vec::new());
        (self.blocks.len() - 1, self.blocks.len() as u16 * 2)
    }

    /// Fills a block: the bytes before its content with the numbers that stand in them, places as later versions have them.
    fn fill(
        &mut self,
        at: usize,
        kind: u8,
        start: usize,
        fields: &[(usize, u16)],
        len: usize,
        content: &[u8],
    ) {
        let is_early = self.version == EARLY;
        let start = match kind {
            _ if !is_early => start,
            0x04 | 0x0d => 0x0a,
            0x06 => 0x08,
            0x07 => 0x12,
            0x08 => 0x1c,
            _ => 0x50,
        };
        let mut data = vec![0; start];
        data[2..4].copy_from_slice(&(at as u16 * 2 + 2).to_le_bytes());
        data[5] = kind;
        data[6..8].copy_from_slice(&(len as u16).to_le_bytes());
        if !is_early {
            data[8..10].copy_from_slice(&(start as u16).to_le_bytes());
        }
        for &(place, value) in fields.iter().filter(|(_, value)| *value != 0) {
            let place = if is_early { place - 2 } else { place };
            data[place..place + 2].copy_from_slice(&value.to_le_bytes());
        }
        data.extend(content);
        data.resize(data.len().next_multiple_of(16), 0);
        let size = (data.len() / 16) as u16;
        data[..2].copy_from_slice(&size.to_le_bytes());
        self.blocks[at] = data;
    }

    /// A string or a list, or 0 if it is empty.
    fn small(&mut self, kind: u8, start: usize, parent: u16, len: usize, content: &[u8]) -> u16 {
        if content.is_empty() {
            return 0;
        }
        let (at, number) = self.room();
        // Lists of options begin where others say what they belong to.
        let parent = if kind == 0x06 { 0 } else { parent };
        self.fill(at, kind, start, &[(0x0a, parent)], len, content);
        number
    }

    fn string(&mut self, parent: u16, text: &[u8]) -> u16 {
        self.small(0x04, 0x0c, parent, text.len(), text)
    }

    fn frame(&mut self, frame: &Frame, parent: u16) -> u16 {
        let is_early = self.version == EARLY;
        let (at, number) = self.room();
        let label_kind = if is_early { 0x04 } else { 0x09 };
        let label = self.small(label_kind, 0x13, number, frame.label.len(), &frame.label);
        let program = self.string(number, &frame.program);
        let mut options = Vec::new();
        for (key, value) in &frame.options {
            let value = match value {
                Value::Number(value) => *value,
                Value::Text(text) => self.string(number, text),
            };
            options.extend([*key, value]);
        }
        let options_kind = if is_early { 0x06 } else { 0x15 };
        let options = self.small(options_kind, 0x0c, number, options.len(), &list(&options));
        let mut fields = vec![(0x0a, parent), (0x0e, program), (0x1e, label), (0x3e, options)];
        match &frame.content {
            Content::Text(ruler, text) => {
                let start = if is_early { 0x50 } else { 0x60 };
                self.fill(at, frame.kind, start, &fields, text.len(), text);
                self.blocks[at][start - ruler.len()..start].copy_from_slice(ruler);
            }
            Content::Frames(frames) => {
                let numbers: Vec<u16> = frames.iter().map(|frame| self.frame(frame, number)).collect();
                self.fill(at, frame.kind, 0x59, &fields, numbers.len(), &list(&numbers));
            }
            Content::Sheet { widths, is_database, rows } => {
                let numbers: Vec<u16> = rows.iter().map(|cells| self.row(cells, number)).collect();
                let forms = if *is_database { self.forms(number) } else { number };
                let widths_kind = if is_early { 0x04 } else { 0x14 };
                let widths = self.small(widths_kind, 0x0c, forms, widths.len(), &list(widths));
                fields.push((if is_early { 0x0c } else { 0x60 }, widths));
                self.fill(at, frame.kind, 0x62, &fields, numbers.len(), &list(&numbers));
            }
        }
        number
    }

    fn row(&mut self, cells: &[Option<Cell>], sheet: u16) -> u16 {
        if cells.is_empty() {
            return 0;
        }
        let (at, row) = self.room();
        let mut numbers = Vec::new();
        for cell in cells {
            // An odd number is an empty cell with a format.
            let Some(cell) = cell else {
                numbers.push(0x3201);
                continue;
            };
            let (at, number) = self.room();
            let formula = self.string(number, &cell.formula);
            let fields = [(0x0a, row), (0x0e, formula), (0x10, u16::from(cell.edge) << 14)];
            let (kind, start) = if cell.is_number { (0x08, 0x1e) } else { (0x07, 0x14) };
            self.fill(at, kind, start, &fields, cell.text.len(), &cell.text);
            numbers.push(number);
        }
        self.fill(at, 0x0d, 0x0c, &[(0x0a, sheet)], numbers.len(), &list(&numbers));
        row
    }

    /// The frames in which a database shows its records.
    fn forms(&mut self, sheet: u16) -> u16 {
        let (at, forms) = self.room();
        let field = self.frame(&text(b"Name", b"", b"shown"), forms);
        self.fill(at, 0x0b, 0x59, &[(0x0a, sheet)], 1, &list(&[field]));
        forms
    }
}

/// A file with a frame.
pub(crate) fn file(version: u16, root: &Frame) -> Vec<u8> {
    let mut maker = Maker { version, blocks: Vec::new() };
    maker.frame(root, 0);
    let blocks = maker.blocks.concat();
    let mut data = vec![0; 0x30];
    data[0] = 3;
    data[6..8].copy_from_slice(&[0xed, 0xfb]);
    data[12..14].copy_from_slice(&version.to_le_bytes());
    data[18..20].copy_from_slice(&((blocks.len() / 16) as u16).to_le_bytes());
    data[24..26].copy_from_slice(&(maker.blocks.len() as u16).to_le_bytes());
    data.extend(blocks);
    data
}
