//! Files as Paige writes them, made here.
#![allow(dead_code, reason = "not every test needs all of it")]

/// What a record says.
#[derive(Clone, Debug)]
pub(crate) enum Said {
    N(i64),
    B(Vec<u8>),
}

pub(crate) use Said::{B, N};

/// Numbers and bytes as a record has them.
pub(crate) fn body(values: &[Said]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut last = None;
    let mut rest = values;
    while let Some((value, after)) = rest.split_first() {
        rest = after;
        match value {
            N(number) if last == Some(*number) => {
                let more = rest.iter().take_while(|value| matches!(value, N(next) if next == number)).count();
                let more = more.min(200);
                rest = &rest[more..];
                if more == 0 { out.push(0x82) } else { out.extend([0xc1, more as u8 + 1]) }
            }
            N(number) => {
                out.push(if number.abs() < 0x1_0000 { 1 } else { 2 });
                let minus = if *number < 0 { "-" } else { "" };
                out.extend(format!("{minus}{:X}", number.abs()).bytes());
                last = Some(*number);
            }
            B(bytes) => {
                out.push(0);
                out.extend(format!("{:X},", bytes.len()).bytes());
                out.extend(bytes);
            }
        }
    }
    out.push(3);
    out
}

/// A record with these bytes.
pub(crate) fn raw(key: u16, element: usize, data: &[u8]) -> Vec<u8> {
    [format!("{key:04X}{:08X}{element:08X}", data.len()).as_bytes(), data].concat()
}

pub(crate) fn record(key: u16, element: usize, values: &[Said]) -> Vec<u8> {
    raw(key, element, &body(values))
}

/// Numbers, all zero but for some.
pub(crate) fn numbers(count: usize, some: &[(usize, i64)]) -> Vec<Said> {
    let mut all = vec![0; count];
    for &(at, number) in some {
        all[at] = number;
    }
    all.into_iter().map(N).collect()
}

/// A look of the version that most files have: a font, a size in points, and other numbers by their place.
pub(crate) fn look(font: i64, points: i64, more: &[(usize, i64)]) -> Vec<Said> {
    let usual = [(1, font), (14, 0xffff), (15, 0xffff), (16, 0xffff), (19, points << 16)];
    numbers(76, &[&usual, more].concat())
}

/// A format of a paragraph: numbers by their place, and tab stops of a kind, a place and a leader.
pub(crate) fn format(some: &[(usize, i64)], tabs: &[[i64; 3]]) -> Vec<Said> {
    let mut all = numbers(29, some);
    all.push(N(tabs.len() as i64));
    all.extend(tabs.iter().flat_map(|&[kind, place, leader]| [kind, place, leader, 0].map(N)));
    all.extend(numbers(6, &[(0, 24)]));
    all
}

/// A font by its name, and its number on the Macintosh.
pub(crate) fn font(name: &[u8], number: i64) -> Vec<Said> {
    let mut place = vec![name.len() as u8];
    place.extend(name);
    place.resize(64, 0);
    [vec![B(place), B(vec![0; 64])], numbers(17, &[(0, 4), (2, number)])].concat()
}

/// A text with all that belongs to it.
#[derive(Clone, Debug)]
pub(crate) struct Text {
    pub(crate) version: u32,
    pub(crate) is_windows: bool,
    pub(crate) dots: i64,
    pub(crate) text: Vec<u8>,
    pub(crate) runs: Vec<(usize, usize)>,
    pub(crate) paras: Vec<(usize, usize)>,
    pub(crate) looks: Vec<Vec<Said>>,
    pub(crate) formats: Vec<Vec<Said>>,
    pub(crate) fonts: Vec<Vec<Said>>,
    /// Records behind the others.
    pub(crate) more: Vec<Vec<u8>>,
}

/// A text of the Macintosh that looks the same everywhere.
pub(crate) fn text(text: &[u8]) -> Text {
    Text {
        version: 0x1_0012,
        is_windows: false,
        dots: 72,
        text: text.to_vec(),
        runs: vec![(0, 0)],
        paras: vec![(0, 0)],
        looks: vec![look(0, 12, &[])],
        formats: vec![format(&[], &[])],
        fonts: vec![font(b"Geneva", 3)],
        more: Vec::new(),
    }
}

impl Text {
    pub(crate) fn bytes(&self) -> Vec<u8> {
        let runs = |runs: &[(usize, usize)]| {
            // The last place comes twice.
            let end = (self.text.len() + 2, runs.last().map_or(0, |run| run.1));
            runs.iter().chain([&end]).flat_map(|run| [N(run.0 as i64), N(run.1 as i64)]).collect::<Vec<_>>()
        };
        let start = format!("FFFF00000006{:08X}\x0177AA\x03", self.version).into_bytes();
        let system = if self.is_windows { 0x101 } else { 1 };
        let at = if self.version >= 0x1_0010 { 7 } else { 4 };
        let document =
            numbers(40, &[(0, self.version.into()), (1, system), (at, self.dots << 16 | self.dots)]);
        let mut bytes = [start, record(0, 0, &document)].concat();
        // Two parts, as longer texts have more than one.
        let half = self.text.len() / 2;
        bytes.extend(record(1, 2, &numbers(44, &[])));
        bytes.extend(record(2, 0, &[B(self.text[..half].to_vec())]));
        bytes.extend(record(2, half, &[B(self.text[half..].to_vec())]));
        bytes.extend(record(4, self.runs.len() + 1, &runs(&self.runs)));
        bytes.extend(record(5, self.paras.len() + 1, &runs(&self.paras)));
        bytes.extend(record(6, self.looks.len(), &[self.looks.concat(), vec![N(0)]].concat()));
        bytes.extend(record(7, self.formats.len(), &self.formats.concat()));
        bytes.extend(record(8, self.fonts.len(), &self.fonts.concat()));
        bytes.extend(self.more.concat());
        bytes
    }
}

/// Something in the text that a look has the number of.
pub(crate) fn object(number: i64, kind: i64, size: [i64; 2], shown: &[u8], data: &[u8]) -> Vec<u8> {
    let mut place = shown.to_vec();
    place.resize(44, 0);
    let values = [
        vec![N(number), N(5), N(kind), N(size[0]), N(size[1])],
        numbers(10, &[]),
        vec![B(place), B(vec![0; 14])],
        numbers(15, &[]),
        vec![B(data.to_vec())],
    ];
    record(20, 0, &values.concat())
}

/// A look of letters in place of which an object stands.
pub(crate) fn place_of(object: i64) -> Vec<Said> {
    look(0, 12, &[(2, 1), (39, object)])
}

/// The last record.
pub(crate) fn end() -> Vec<u8> {
    raw(0xfffe, 0x1_0012, b"\x0177AA\x03")
}
