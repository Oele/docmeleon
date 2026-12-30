//! Makes files as WordStar for Windows does.
#![allow(dead_code, reason = "not every test needs all of it")]

/// An inch in the lengths of a file.
pub(crate) const INCH: u16 = 720;
/// The number of the first group that is added, and of the first paragraph style and its item.
pub(crate) const FIRST_GROUP: u16 = 7;
pub(crate) const FIRST_STYLE: u16 = 1;
const FIRST_RECORD: usize = 2;

/// The kinds of groups: a text, and a picture.
pub(crate) const TEXT: u16 = 0x11;
pub(crate) const PICTURE: u16 = 0x05;

pub(crate) fn words(words: &[u16]) -> Vec<u8> {
    words.iter().flat_map(|n| n.to_le_bytes()).collect()
}

/// Puts words at places, both counted in words.
pub(crate) fn sparse(len: usize, places: &[(usize, u16)]) -> Vec<u8> {
    let mut all = vec![0; len];
    for &(at, word) in places {
        all[at] = word;
    }
    words(&all)
}

/// A style of a paragraph.
#[derive(Clone)]
pub(crate) struct Style {
    pub(crate) name: usize,
    pub(crate) record: Vec<u8>,
}

impl Style {
    /// One with a number for its name, which is 12 points high in the first font.
    pub(crate) fn new(name: usize, id: u16) -> Style {
        let mut record = vec![0; 232];
        record[4..6].copy_from_slice(&0x4ffu16.to_le_bytes());
        let style = Style { name, record }.word(0, id).word(2, id).word(0x18, 120).word(0x1a, 144);
        style.word(0x1c, 400).byte(0x1e, 1).byte(0x38, 8)
    }

    pub(crate) fn byte(mut self, at: usize, byte: u8) -> Style {
        self.record[at] = byte;
        self
    }

    pub(crate) fn word(mut self, at: usize, word: u16) -> Style {
        self.record[at..at + 2].copy_from_slice(&word.to_le_bytes());
        self
    }

    pub(crate) fn of(self, base: u16) -> Style {
        self.word(2, base)
    }

    /// Tab stops, each with its place and its kind.
    pub(crate) fn tabs(mut self, tabs: &[(u16, u8)]) -> Style {
        for (at, &(place, kind)) in tabs.iter().enumerate() {
            self = self.word(0x70 + 4 * at, place).byte(0x72 + 4 * at, kind);
        }
        self
    }
}

/// A style of a frame with these margins, from the left one on in the way of the clock.
pub(crate) fn frame_style(margins: [u16; 4], columns: u8, gap: u16) -> Vec<u8> {
    let mut record = vec![0; 87];
    record[10..18].copy_from_slice(&words(&margins));
    record[18..21].fill(0xff);
    record[26] = columns;
    record[81..83].copy_from_slice(&gap.to_le_bytes());
    record
}

/// A frame: what kind it is, what it holds, and in which group that is.
#[derive(Clone)]
pub(crate) struct Frame(pub(crate) [u16; 54]);

impl Frame {
    /// The frame style is counted from 0 here.
    pub(crate) fn new(kind: u16, style: u16, edges: [u16; 4], group: u16) -> Frame {
        let mut frame = Frame([0; 54]).with(5, kind).with(0, style).with(34, group);
        frame.0[1..5].copy_from_slice(&edges);
        frame
    }

    pub(crate) fn with(mut self, at: usize, word: u16) -> Frame {
        self.0[at] = word;
        self
    }

    /// A page of 8.5 by 11 inches, with this number, whose text begins at this place.
    pub(crate) fn page(group: u16, number: u16, start: usize) -> Frame {
        let edges = [0, 0, 17 * INCH / 2 - 1, 11 * INCH - 1];
        Frame::new(1, 0, edges, group).with(20, number).with(21, number).with(35, start as u16)
    }
}

/// A group of the file.
#[derive(Clone)]
pub(crate) struct Group {
    name: String,
    kind: u16,
    text_len: usize,
    cells: u16,
    body: Body,
}

#[derive(Clone)]
enum Body {
    /// Each with the last eight bytes of its entry.
    Items(Vec<Option<(Vec<u8>, [u16; 4])>>),
    Data(Vec<u8>),
}

fn items(name: &str, kind: u16, items: Vec<Vec<u8>>) -> Group {
    let some = items.into_iter().map(|item| (!item.is_empty()).then_some((item, [0; 4])));
    let items = std::iter::once(None).chain(some).collect();
    Group { name: name.into(), kind, text_len: 0, cells: 0, body: Body::Items(items) }
}

/// A text in blocks. The first one stands last in the group.
pub(crate) fn text(text: &[u8]) -> Group {
    let blocks: Vec<&[u8]> = text.chunks(1008).collect();
    let count = blocks.len() as u16;
    let mut all = vec![Some((Vec::new(), [0, 0, 0, count]))];
    for (at, block) in blocks.iter().enumerate().rev() {
        let mut data = block.to_vec();
        data.resize(1008, 0x55);
        all.push(Some((data, [0, block.len() as u16, 0, count - 1 - at as u16])));
    }
    Group { name: String::new(), kind: TEXT, text_len: text.len(), cells: 0, body: Body::Items(all) }
}

/// The text of a table: that of each cell from 1 on, and the item that says where they are.
pub(crate) fn cells(number: u16, own: &[&[u8]]) -> (Group, Vec<u8>) {
    let mut all = Vec::new();
    let mut list = vec![0; 10];
    for cell in own {
        list.extend((all.len() as u32).to_le_bytes());
        list.extend((cell.len() as u16).to_le_bytes());
        list.extend([0; 4]);
        all.extend(*cell);
        all.push(0x10);
    }
    (Group { cells: number, ..text(&all) }, list)
}

pub(crate) fn picture(data: Vec<u8>) -> Group {
    Group { name: String::new(), kind: PICTURE, text_len: 0, cells: 0, body: Body::Data(data) }
}

pub(crate) fn grid(all: Vec<Vec<u8>>) -> Group {
    Group { name: "TABL1000".into(), ..items("", 0x12, all) }
}

/// What a file is made of.
#[derive(Clone, Default)]
pub(crate) struct Made {
    pub(crate) fonts: Vec<(&'static str, u8, u8)>,
    pub(crate) names: Vec<&'static str>,
    pub(crate) styles: Vec<Style>,
    pub(crate) frame_styles: Vec<Vec<u8>>,
    pub(crate) numbers: Vec<Vec<u8>>,
    pub(crate) cells: Vec<Vec<u8>>,
    pub(crate) pages: Vec<Vec<Frame>>,
    pub(crate) groups: Vec<Group>,
}

impl Made {
    /// One page with this text, in one style with no name.
    pub(crate) fn new(own: &[u8]) -> Made {
        Made {
            fonts: vec![("Tms Rmn", 0x12, 0), ("Symbol", 0x02, 2), ("Terminal", 0x31, 254)],
            names: vec!["Body", "Head"],
            styles: vec![Style::new(0, FIRST_STYLE)],
            frame_styles: vec![frame_style([INCH; 4], 1, 0)],
            pages: vec![vec![Frame::page(FIRST_GROUP, 1, 0)]],
            groups: vec![text(own)],
            ..Made::default()
        }
    }

    pub(crate) fn add(&mut self, group: Group) -> u16 {
        self.groups.push(group);
        FIRST_GROUP + self.groups.len() as u16 - 1
    }

    fn fonts(&self) -> Group {
        let (mut places, mut names, mut table) = (Vec::new(), Vec::new(), vec![0; 4]);
        for (number, &(name, family, set)) in self.fonts.iter().enumerate() {
            places.extend((names.len() as u16).to_le_bytes());
            names.extend(name.bytes().chain([0]));
            let mut entry = [0; 42];
            entry[..name.len()].copy_from_slice(name.as_bytes());
            (entry[39], entry[40], entry[41]) = (family, set, number as u8);
            table.extend(entry);
        }
        items("FONTS", 3, vec![places, names, table])
    }

    fn styles(&self) -> [Group; 2] {
        let mut names = Vec::new();
        for name in &self.names {
            let mut own = name.as_bytes().to_vec();
            own.resize(17, 0);
            names.extend(own);
        }
        let mut all = vec![names];
        // The first number is no style.
        let mut list = vec![0; 14];
        for (at, style) in self.styles.iter().enumerate() {
            let item = if style.record.is_empty() { 0 } else { FIRST_RECORD + at };
            let mut entry = words(&[0, 0, 0, FIRST_STYLE + at as u16, item as u16, 0, 0]);
            entry[11] = style.name as u8;
            list.extend(entry);
            all.push(style.record.clone());
        }
        all.extend(self.frame_styles.clone());
        [items("STYLES", 4, all), items("styinfo", 6, vec![vec![0; 2], vec![0; 2], list])]
    }

    fn pages(&self) -> Group {
        let count = self.pages.len() as u16;
        let first = (FIRST_RECORD + self.styles.len()) as u16;
        let one = |(at, frames): (usize, &Vec<Frame>)| {
            let mut frames = frames.clone();
            let own = at as u16 + 1;
            if let Some(page) = frames.first_mut() {
                page.0[12] = own - 1;
                page.0[14] = if own < count { own + 1 } else { 0 };
            }
            let styled = frames.into_iter().map(|frame| frame.clone().with(0, frame.0[0] + first));
            styled.flat_map(|frame| words(&frame.0)).collect()
        };
        items("PAGES", 2, self.pages.iter().enumerate().map(one).collect())
    }

    pub(crate) fn file(&self) -> Vec<u8> {
        let [styles, list] = self.styles();
        let mut groups = vec![
            items("BUFMAN", 7, self.cells.clone()),
            items("MISC", 1, self.numbers.clone()),
            self.pages(),
            self.fonts(),
            styles,
            list,
        ];
        groups.extend(self.groups.iter().cloned());
        let mut file = b"# VV # 5.00\r\n".to_vec();
        file.resize(0x248 + 72 * groups.len() + 2, 0);
        for (at, word) in [(0x0d, 497), (0x0f, 72), (0xe1, 1), (0xe7, 2), (0x13f, 3)] {
            file[at..at + 2].copy_from_slice(&u16::to_le_bytes(word));
        }
        for (at, group) in groups.iter().enumerate() {
            let place = file.len() as u32;
            let name = if group.name.is_empty() { format!("WORK{}", 1000 + at) } else { group.name.clone() };
            let (count, len) = match &group.body {
                Body::Data(data) => {
                    file.extend(data);
                    (0, data.len())
                }
                Body::Items(own) => {
                    let mut data = Vec::new();
                    for (number, item) in own.iter().enumerate() {
                        let (from, len, more) = match item {
                            Some((bytes, more)) if bytes.is_empty() => (u32::MAX, 0, *more),
                            Some((bytes, more)) => (data.len() as u32, bytes.len() as u16 + 8, *more),
                            None => (u32::MAX, 0, [0; 4]),
                        };
                        file.extend((number as u16).to_le_bytes());
                        file.extend(from.to_le_bytes());
                        file.extend(len.to_le_bytes());
                        file.extend(words(&more));
                        if len > 0 {
                            data.extend(words(&[0, at as u16 + 1, 0, number as u16]));
                            data.extend(item.iter().flat_map(|(bytes, _)| bytes));
                        }
                    }
                    file.extend(data);
                    (own.len(), 0)
                }
            };
            let entry = &mut file[0x248 + 72 * at..][..72];
            let called = format!("{name}.!LG");
            entry[..called.len().min(12)].copy_from_slice(&called.as_bytes()[..called.len().min(12)]);
            entry[14..16].copy_from_slice(&group.kind.to_le_bytes());
            entry[26..30].copy_from_slice(&place.to_le_bytes());
            entry[30..34].copy_from_slice(&(group.text_len as u32).to_le_bytes());
            entry[34..38].copy_from_slice(&(len as u32).to_le_bytes());
            entry[40..44].copy_from_slice(&words(&[count as u16, group.cells]));
        }
        file
    }
}

/// A level of a number style: its kind, its bits, and the text before and after the number.
pub(crate) fn level(kind: u8, bits: u8, before: &str, after: &str) -> Vec<u8> {
    let mut level = vec![0; 52];
    (level[16], level[17], level[51]) = (kind << 5, bits, b'.');
    level[18..18 + before.len()].copy_from_slice(before.as_bytes());
    level[34..34 + after.len()].copy_from_slice(after.as_bytes());
    level
}

/// A drawing that has these parts, each with what it says of its place, and a picture of Windows if it is one.
pub(crate) fn drawing(parts: &[(Option<&[u8]>, [u16; 4])]) -> Vec<u8> {
    let mut out = b"\x02\x01\x00\x01".to_vec();
    for (metafile, window) in parts {
        let mut part = vec![0; 42];
        part[0] = if metafile.is_some() { 0x1e } else { 0x02 };
        part.extend(words(window));
        out.extend([part.len() as u8, 0x07]);
        for byte in part {
            // What looks like a run is one.
            out.extend(if byte == 0xff { vec![0xff, 1, 0xff] } else { vec![byte] });
        }
        for piece in metafile.unwrap_or_default().chunks(300) {
            out.push(0xff);
            out.extend((piece.len() as u16).to_le_bytes());
            out.push(0x26);
            out.extend(piece);
        }
    }
    out.extend(b"\0\xfe");
    out
}

/// A picture of Windows with nothing in it but its end.
pub(crate) const METAFILE: [u8; 24] =
    [1, 0, 9, 0, 0, 3, 12, 0, 0, 0, 0, 0, 3, 0, 0, 0, 0, 0, 3, 0, 0, 0, 0, 0];
