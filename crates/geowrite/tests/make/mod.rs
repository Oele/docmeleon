//! Makes files of GeoWrite by hand, for the tests.
#![allow(dead_code, reason = "not every test uses all of it")]

pub(crate) mod commodore;
pub(crate) mod old;

/// Two bytes for each number.
pub(crate) fn words(numbers: &[u16]) -> Vec<u8> {
    numbers.iter().flat_map(|number| number.to_le_bytes()).collect()
}

/// Bytes of this length with some of them set.
pub(crate) fn bytes(len: usize, set: &[(usize, &[u8])]) -> Vec<u8> {
    let mut all = vec![0; len];
    for (at, bytes) in set {
        all[*at..at + bytes.len()].copy_from_slice(bytes);
    }
    all
}

/// An array in a chunk. All elements are as long as each other if `size` says how long.
pub(crate) fn array(size: Option<usize>, head: usize, elements: &[Vec<u8>]) -> Vec<u8> {
    let mut all = words(&[elements.len() as u16, size.unwrap_or(0) as u16, 0, head as u16]);
    all.resize(head, 0);
    if size.is_none() {
        let mut at = head + 2 * elements.len();
        for element in elements {
            all.extend_from_slice(&(at as u16).to_le_bytes());
            at += element.len();
        }
    }
    all.extend(elements.iter().flatten());
    all
}

/// A block with chunks. `more` comes between its head and the list of its chunks; the first chunk has the handle
/// `16 + more.len()`.
pub(crate) fn chunks(kind: u16, more: &[u8], chunks: &[Vec<u8>]) -> Vec<u8> {
    let list = 16 + more.len();
    let mut data = Vec::new();
    let mut places = Vec::new();
    for chunk in chunks {
        data.extend_from_slice(&(chunk.len() as u16 + 2).to_le_bytes());
        places.push((list + 2 * chunks.len() + data.len()) as u16);
        data.extend_from_slice(chunk);
    }
    let len = list + 2 * chunks.len() + data.len();
    let mut all = words(&[0, list as u16, 0, kind, len as u16, chunks.len() as u16, 0, 0]);
    all.extend_from_slice(more);
    all.extend(words(&places));
    all.extend(data);
    all
}

/// The blocks of a file.
#[derive(Default)]
pub(crate) struct Blocks(pub(crate) Vec<Vec<u8>>);

impl Blocks {
    pub(crate) fn add(&mut self, block: Vec<u8>) -> u16 {
        self.0.push(block);
        self.number(self.0.len() - 1)
    }

    pub(crate) fn number(&self, place: usize) -> u16 {
        (32 + 12 * place) as u16
    }

    /// An array over blocks with so many elements in each.
    pub(crate) fn large(&mut self, size: usize, data: &[u8], in_each: usize) -> u16 {
        let mut lines = vec![bytes(8, &[(0, &[0xff; 4])])];
        let mut last = 0;
        for part in data.chunks(size * in_each) {
            let elements: Vec<Vec<u8>> = part.chunks(size).map(<[u8]>::to_vec).collect();
            last += elements.len() as u32;
            let block = self.add(chunks(0, &[0; 8], &[array(Some(size), 8, &elements)]));
            let mut line = (last - 1).to_le_bytes().to_vec();
            line.extend(words(&[part.len() as u16, block]));
            lines.push(line);
        }
        let more = words(&[lines.len() as u16, 32, 0, 0, size as u16, 0, 0, 0]);
        self.add(chunks(0, &more, &[array(Some(8), 8, &lines)]))
    }

    /// The same for elements that are not as long as each other, one in each block.
    pub(crate) fn large_of_any(&mut self, all: &[Vec<u8>]) -> u16 {
        let mut lines = vec![bytes(8, &[(0, &[0xff; 4])])];
        for (n, element) in all.iter().enumerate() {
            let block = self.add(chunks(0, &[0; 8], &[array(None, 8, std::slice::from_ref(element))]));
            lines.push(words(&[n as u16, 0, element.len() as u16, block]));
        }
        let more = words(&[lines.len() as u16, 32, 0, 0, 0, 0, 0, 0]);
        self.add(chunks(0, &more, &[array(Some(8), 8, &lines)]))
    }

    /// The whole file.
    pub(crate) fn file(&self, name: &[u8], map: u16) -> Vec<u8> {
        let mut all = bytes(
            256,
            &[(0, &[0xc7, 0x45, 0xc1, 0x53]), (4, name), (40, &[2, 0]), (56, b"WDAT\0\0WP00\0\0")],
        );
        // The 5th of May 1994 at 13:07.
        all[200..204].copy_from_slice(&words(&[14 << 9 | 5 << 5 | 5, 13 << 11 | 7 << 5]));
        self.after(all, 0, map)
    }

    /// The whole file from before version 2, in which places are counted from its begin.
    pub(crate) fn old_file(&self, name: &[u8], notes: &[u8], map: u16) -> Vec<u8> {
        let all = bytes(
            200,
            &[(0, &[0xc7, 0x45, 0xcf, 0x53, 1]), (20, b"WDAT\0\0WP00\0\0"), (32, name), (68, notes)],
        );
        self.after(all, 200, map)
    }

    /// The blocks and their list after the head of a file, of which so much counts for places.
    fn after(&self, mut all: Vec<u8>, before: usize, map: u16) -> Vec<u8> {
        let mut data = vec![0; 8];
        let mut list = words(&[0xfb, 0, 0, 0, (32 + 12 * self.0.len()) as u16, 0, 0, 0, 0, 0, map]);
        list.resize(32, 0);
        for block in &self.0 {
            list.extend_from_slice(&[0, 0, 0xff, 1, 0, 0]);
            list.extend_from_slice(&(block.len() as u16).to_le_bytes());
            list.extend_from_slice(&((before + data.len()) as u32).to_le_bytes());
            data.extend_from_slice(block);
        }
        let mut head = words(&[0xadeb, list.len() as u16]);
        head.extend_from_slice(&((before + data.len()) as u32).to_le_bytes());
        data[..8].copy_from_slice(&head);
        all.extend(data);
        all.extend(list);
        all
    }
}

/// Where runs begin, and their elements.
pub(crate) type Runs = Vec<(u32, u16)>;

fn runs(runs: &Runs) -> Vec<Vec<u8>> {
    let last = [(0xff_ffff, 0xffff)];
    let run = |&(start, element): &(u32, u16)| {
        let mut run = start.to_le_bytes()[..3].to_vec();
        run.extend_from_slice(&element.to_le_bytes());
        run
    };
    runs.iter().chain(&last).map(run).collect()
}

/// A short text, as headers, footers and boxes have it.
#[derive(Clone)]
pub(crate) struct Short {
    pub(crate) text: Vec<u8>,
    pub(crate) chars: Runs,
    pub(crate) paras: Runs,
    pub(crate) graphics: Runs,
}

impl Short {
    pub(crate) fn new(text: &[u8]) -> Short {
        Short { text: text.to_vec(), chars: vec![(0, 0)], paras: vec![(0, 0)], graphics: Vec::new() }
    }
}

/// Something that stands beside the text.
pub(crate) enum Beside {
    /// A text with its middle, its width and its height.
    Text(Short, [i32; 2], [u16; 2]),
    /// Another object, by the number of its class.
    Other(u16, [i32; 2], [u16; 2]),
    /// Objects in a group, which has its middle here.
    Group([i32; 2], Vec<Beside>),
}

/// The chunks of a block with objects.
#[derive(Default)]
struct Objects(Vec<Vec<u8>>);

impl Objects {
    /// The handle of the first one.
    const FIRST: usize = 0x42;

    fn add(&mut self, chunk: Vec<u8>) -> u16 {
        self.0.push(chunk);
        (Objects::FIRST + 2 * (self.0.len() - 1)) as u16
    }

    fn short(&mut self, class: [u16; 2], short: &Short) -> u16 {
        let mut text = short.text.clone();
        text.push(0);
        let text = self.add(text);
        let [chars, paras, graphics] =
            [&short.chars, &short.paras, &short.graphics].map(|of| self.add(array(Some(5), 12, &runs(of))));
        let mut object = words(&class);
        object.extend(bytes(4 + 17, &[(0, &[8])]));
        object.extend(words(&[text, chars, paras, 0, 0]));
        object.push(0x79);
        object.extend(bytes(30, &[]));
        object.extend_from_slice(&[0x07, 0x48, 6, 0]);
        object.extend(words(&[graphics]));
        self.add(object)
    }

    /// Objects one after the other. The first one's handle.
    fn list(&mut self, all: &[Beside]) -> u16 {
        let mut next = 1;
        for beside in all.iter().rev() {
            let (class, middle, size, inside) = match beside {
                Beside::Text(short, middle, size) => {
                    ([0x3003, 0x15], middle, *size, self.short([0x3003, 0x13], short))
                }
                Beside::Other(class, middle, size) => ([0x3003, *class], middle, *size, 0),
                Beside::Group(middle, all) => ([0x3003, 0x0d], middle, [10, 10], self.list(all)),
            };
            next = self.object(class, next, *middle, size, inside);
        }
        next
    }

    fn object(&mut self, class: [u16; 2], next: u16, middle: [i32; 2], size: [u16; 2], inside: u16) -> u16 {
        let mut place = bytes(40, &[]);
        place[2..6].copy_from_slice(&middle[0].to_le_bytes());
        place[8..12].copy_from_slice(&middle[1].to_le_bytes());
        place[14..16].copy_from_slice(&size[0].to_le_bytes());
        place[18..20].copy_from_slice(&size[1].to_le_bytes());
        let place = self.add(place);
        let mut object = words(&[class[0], class[1], 6, next, 0x4000, 0, 0]);
        object.resize(23, 0);
        object.extend(words(&[place, 0, 0, 0, inside, 0x4000]));
        self.add(object)
    }

    fn layer(&mut self, class: u16, all: &[Beside]) {
        let first = self.list(all);
        let mut layer = words(&[0x6000, class, 6]);
        layer.resize(51, 0);
        layer.extend(words(&[first, 0x4000]));
        self.add(layer);
    }

    /// The block, with these bytes from its 26th on.
    fn block(self, more: &[u8]) -> Vec<u8> {
        chunks(2, &bytes(Objects::FIRST - 16, &[(10, more)]), &self.0)
    }
}

/// A master page: what stands in its header and footer, and beside them.
#[derive(Default)]
pub(crate) struct Master {
    pub(crate) bands: [Option<Short>; 2],
    pub(crate) beside: Vec<Beside>,
}

/// A document in parts.
pub(crate) struct Made {
    pub(crate) text: Vec<u8>,
    pub(crate) chars: Runs,
    pub(crate) paras: Runs,
    pub(crate) graphics: Runs,
    pub(crate) links: Runs,
    pub(crate) char_looks: Vec<Vec<u8>>,
    pub(crate) para_looks: Vec<Vec<u8>>,
    pub(crate) graphic_looks: Vec<Vec<u8>>,
    pub(crate) link_looks: Vec<Vec<u8>>,
    /// Which of the looks for graphics are pictures, and what is drawn in them.
    pub(crate) drawn: Vec<(usize, Vec<Vec<u8>>)>,
    pub(crate) styles: Vec<Vec<u8>>,
    /// Sections, and their master pages.
    pub(crate) sections: Vec<(Vec<u8>, Vec<Master>)>,
    /// How many letters stand where: in which section, and how far down.
    pub(crate) parts: Vec<(u32, u16, i32)>,
    /// Where these stand from left to right, and how wide they are; those that are not here between the margins.
    pub(crate) columns: Vec<[u16; 2]>,
    pub(crate) beside: Vec<Beside>,
    /// How many letters go in one block.
    pub(crate) in_each: usize,
}

/// A picture in the text, with its size in points.
pub(crate) fn picture(width: u8, height: u8) -> Vec<u8> {
    bytes(50, &[(0, &[1]), (7, &[width, 0, height])])
}

/// Some rows of a bitmap, as what is drawn: the first ones, which say where they stand, or more of them.
pub(crate) fn rows(is_first: bool, head: [u16; 9], kind: [u8; 2], colors: &[u8], data: &[u8]) -> Vec<u8> {
    let [width, height, start, count, _, place, own, x, y] = head;
    let mut all = if is_first { vec![0x50, 0, 0, 0, 0, 0, 0] } else { vec![0x54, 0, 0] };
    all.extend(words(&[width, height]));
    all.extend(kind);
    all.extend(words(&[start, count, 0, place, own, x, y]));
    all.extend_from_slice(colors);
    all.extend_from_slice(data);
    all
}

/// Letters of 12 points in the font like Times.
pub(crate) fn char_look(style: u16, font: u16, size: u8, bits: u8) -> Vec<u8> {
    let mut look =
        bytes(38, &[(0, &[1]), (8, &[size]), (10, &[bits]), (17, &[100, 100]), (21, &[25]), (24, &[15])]);
    look[3..5].copy_from_slice(&style.to_le_bytes());
    look[5..7].copy_from_slice(&font.to_le_bytes());
    look
}

/// A paragraph with these bits and tab stops.
pub(crate) fn para_look(style: u16, bits: u16, tabs: &[[u8; 8]]) -> Vec<u8> {
    let mut look = bytes(
        72,
        &[(0, &[1]), (20, &[1]), (27, &[15]), (31, &[tabs.len() as u8, 8, 16, 8, 25, 89]), (41, &[32, 1])],
    );
    look[3..5].copy_from_slice(&style.to_le_bytes());
    look[11..13].copy_from_slice(&bits.to_le_bytes());
    look.extend(tabs.iter().flatten());
    look
}

/// A style based on another one, for letters and paragraphs with these elements.
pub(crate) fn style(base: u16, private: u16, chars: u16, paras: u16, name: &[u8]) -> Vec<u8> {
    let mut style = bytes(21, &[(0, &[1])]);
    for (at, number) in [(3, base), (13, private), (17, chars), (19, paras)] {
        style[at..at + 2].copy_from_slice(&number.to_le_bytes());
    }
    style.extend_from_slice(name);
    style
}

/// Something in the text that changes: its kind and how it is shown.
pub(crate) fn variable(kind: u16, way: u16) -> Vec<u8> {
    let mut look = bytes(50, &[(0, &[1]), (11, &[1])]);
    look[20..22].copy_from_slice(&kind.to_le_bytes());
    look[22..24].copy_from_slice(&way.to_le_bytes());
    look
}

/// A section of this many columns, with an inch around it.
pub(crate) fn section(flags: u16, first: u16, columns: u16) -> Vec<u8> {
    let mut section = bytes(60, &[(0, &[1])]);
    let inch = 72 * 8;
    let all = [flags, first, 1, columns, 0, 72, inch, inch + 8, inch + 16, inch + 24];
    section[3..23].copy_from_slice(&words(&all));
    section[42] = 1;
    section.extend_from_slice(b"Main");
    section
}

impl Made {
    pub(crate) fn new(text: &[u8]) -> Made {
        Made {
            text: text.to_vec(),
            chars: vec![(0, 0)],
            paras: vec![(0, 0)],
            graphics: Vec::new(),
            links: vec![(0, 0)],
            char_looks: vec![char_look(0, 0x1000, 12, 0)],
            para_looks: vec![para_look(0, 0, &[])],
            graphic_looks: Vec::new(),
            link_looks: vec![bytes(10, &[(0, &[1]), (3, &[0xff; 6])])],
            styles: vec![style(0xffff, 0, 0, 0, b"Normal")],
            sections: vec![(section(0, 1, 1), vec![Master::default()])],
            parts: Vec::new(),
            columns: Vec::new(),
            drawn: Vec::new(),
            beside: Vec::new(),
            in_each: 1000,
        }
    }

    pub(crate) fn file(&self) -> Vec<u8> {
        let mut blocks = Blocks::default();
        let mut graphic_looks = self.graphic_looks.clone();
        for (place, all) in &self.drawn {
            let block = blocks.large_of_any(all);
            graphic_looks[*place][5..7].copy_from_slice(&block.to_le_bytes());
        }
        let mut elements =
            |size: Option<usize>, all: &[Vec<u8>]| blocks.add(chunks(0, &[], &[array(size, 12, all)]));
        let chars = elements(Some(38), &self.char_looks);
        let paras = elements(None, &self.para_looks);
        let graphics = elements(Some(50), &graphic_looks);
        let links = elements(Some(10), &self.link_looks);
        let styles = elements(None, &self.styles);

        let mut text = self.text.clone();
        text.push(0);
        let text = blocks.large(1, &text, self.in_each);
        let [char_runs, para_runs, graphic_runs, link_runs] =
            [&self.chars, &self.paras, &self.graphics, &self.links]
                .map(|of| blocks.large(5, &runs(of).concat(), 100));
        let mut object = words(&[0x6000, 1, 6]);
        object.resize(6 + 17, 0);
        object.extend(words(&[text, char_runs, para_runs, 0, 0]));
        object.push(0xf9);
        object.resize(100, 0);
        for (tag, runs) in [(0x4803, link_runs), (0x4807, graphic_runs)] {
            object.extend(words(&[tag, 6, runs]));
        }
        let part = |(n, &(letters, section, top)): (usize, &(u32, u16, i32))| {
            let mut part = bytes(54, &[]);
            let [left, width] = self.columns.get(n).copied().unwrap_or([72, 466]);
            part[10..12].copy_from_slice(&left.to_le_bytes());
            part[18..20].copy_from_slice(&width.to_le_bytes());
            part[..4].copy_from_slice(&letters.to_le_bytes());
            part[8..10].copy_from_slice(&section.to_le_bytes());
            part[14..18].copy_from_slice(&top.to_le_bytes());
            part
        };
        let parts = array(Some(54), 8, &self.parts.iter().enumerate().map(part).collect::<Vec<_>>());
        let text = blocks.add(chunks(2, &[0; 14], &[object, parts]));

        let mut layer = Objects::default();
        layer.layer(2, &self.beside);
        let beside = blocks.add(layer.block(&[]));

        let mut sections = Vec::new();
        for (section, masters) in &self.sections {
            let mut section = section.clone();
            section[7..9].copy_from_slice(&(masters.len() as u16).to_le_bytes());
            for (n, master) in masters.iter().enumerate() {
                let number = blocks.number(blocks.0.len());
                let mut layer = Objects::default();
                let mut places = Vec::new();
                for (n, band) in master.bands.iter().enumerate() {
                    let Some(band) = band else {
                        places.extend([0; 4]);
                        continue;
                    };
                    let inside = layer.short([0x6000, 5], band);
                    // 20 points from the edges of a page of 792 points.
                    let middle = [25, 767][n];
                    let band = layer.object([0x6000, 4], 1, [300, middle], [400, 10], inside);
                    places.extend(words(&[band, number]));
                }
                layer.layer(3, &master.beside);
                assert_eq!(blocks.add(layer.block(&places)), number);
                section[23 + 2 * n..25 + 2 * n].copy_from_slice(&number.to_le_bytes());
            }
            sections.push(section);
        }

        let mut own = words(&[chars, paras, graphics, links, 0, styles, 0, 0, 0, beside, 1, 1, 612, 792]);
        own.resize(84, 0);
        // The 6th of June 1995 at 9:30.
        own[52..56].copy_from_slice(&words(&[15 << 9 | 6 << 5 | 6, 9 << 11 | 30 << 5]));
        let mut article = bytes(37, &[(0, &[1])]);
        article[3..5].copy_from_slice(&text.to_le_bytes());
        let map = blocks.add(chunks(0, &own, &[array(None, 12, &sections), array(None, 12, &[article])]));
        blocks.file(b"Test\xa5", map)
    }
}
