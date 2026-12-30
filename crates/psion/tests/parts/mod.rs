//! Files of the Series 5, made of their parts.
#![allow(dead_code, reason = "not every test needs all of them")]

pub(crate) const PASSWORD: u32 = 0x1000_00cd;
pub(crate) const STYLES: u32 = 0x1000_0104;
pub(crate) const PAGES: u32 = 0x1000_0105;
pub(crate) const TEXT: u32 = 0x1000_0106;
pub(crate) const LAYOUT: u32 = 0x1000_0143;

/// How long the head of a file is: what is put before its parts starts there.
pub(crate) const HEAD: usize = 20;

pub(crate) fn long(n: u32) -> Vec<u8> {
    n.to_le_bytes().to_vec()
}

/// A code with a long.
pub(crate) fn code(code: u8, n: u32) -> Vec<u8> {
    [vec![code], long(n)].concat()
}

/// Bytes with how many they are.
pub(crate) fn counted(text: &[u8]) -> Vec<u8> {
    let len = text.len();
    let count = match len {
        0..=0x7f => vec![(len << 1) as u8],
        0x80..=0x3fff => ((len << 2 | 1) as u16).to_le_bytes().to_vec(),
        _ => long((len << 3 | 3) as u32),
    };
    [&count, text].concat()
}

/// Codes with how long they are.
pub(crate) fn list(codes: &[&[u8]]) -> Vec<u8> {
    let codes = codes.concat();
    [long(codes.len() as u32), codes].concat()
}

pub(crate) fn font(name: &str, screen: u8) -> Vec<u8> {
    [&[0x22, name.len() as u8 + 1], name.as_bytes(), &[screen]].concat()
}

/// A file: its head, something that parts tell the place of, the parts and the table.
pub(crate) fn file(before: &[u8], parts: &[(u32, Vec<u8>)]) -> Vec<u8> {
    file_and_end(before, parts).0
}

/// The same, and where the last of its parts ends.
pub(crate) fn file_and_end(before: &[u8], parts: &[(u32, Vec<u8>)]) -> (Vec<u8>, usize) {
    let mut data = vec![0x37, 0, 0, 0x10, 0x6d, 0, 0, 0x10, 0x7f, 0, 0, 0x10, 0xfe, 0x9f, 0x08, 0x55];
    data.extend([0; 4]);
    data.extend(before);
    let mut table = vec![2 * parts.len() as u8];
    for (number, part) in parts {
        table.extend([long(*number), long(data.len() as u32)].concat());
        data.extend(part);
    }
    let end = data.len();
    data[16..20].copy_from_slice(&(end as u32).to_le_bytes());
    data.extend(table);
    (data, end)
}

/// The same parts with the table before them, so that the file may end in the last one.
pub(crate) fn with_table_first(data: &[u8], parts: &[(u32, Vec<u8>)]) -> Vec<u8> {
    let len = 1 + 8 * parts.len();
    let mut table = vec![2 * parts.len() as u8];
    let mut place = HEAD + len;
    for (number, part) in parts {
        table.extend([long(*number), long(place as u32)].concat());
        place += part.len();
    }
    let mut out = [&data[..HEAD], &table, &data[HEAD..]].concat();
    out[16..20].copy_from_slice(&(HEAD as u32).to_le_bytes());
    out
}

pub(crate) struct Look {
    pub(crate) paras: Vec<u8>,
    pub(crate) chars: Vec<u8>,
}

/// The first style, and the others with their names and levels.
pub(crate) fn styles_part(normal: &Look, others: &[(&str, u32, Look)]) -> Vec<u8> {
    let count = others.len() as u8;
    let mut out = [&normal.paras[..], &normal.chars, &long(u32::from(b'n')), &[count]].concat();
    others.iter().for_each(|_| out.extend(long(u32::from(b'k'))));
    out.push(count);
    for (name, level, look) in others {
        out.extend(
            [&[(name.len() << 2 | 2) as u8], name.as_bytes(), &long(0x1000_004f), &long(*level)].concat(),
        );
        out.extend([&look.chars[..], &look.paras].concat());
    }
    out.extend(vec![0xff; others.len()]);
    out
}

pub(crate) fn no_styles() -> Vec<u8> {
    styles_part(&Look { paras: list(&[]), chars: list(&[]) }, &[])
}

pub(crate) fn pages_part(
    first: u32,
    edges: [u32; 6],
    header: &[u8],
    footer: &[u8],
    paper: [u32; 2],
) -> Vec<u8> {
    let edges = edges.map(long).concat();
    [&long(first)[..], &edges, header, footer, &long(0x1000_00fd), &long(paper[0]), &long(paper[1])].concat()
}

/// Pages with nothing on them.
pub(crate) fn pages() -> Vec<u8> {
    pages_part(1, [720, 720, 1800, 1800, 1440, 1440], &[0; 5], &[0; 5], [11906, 16838])
}

/// A file with only a text.
pub(crate) fn plain(text: &[u8]) -> Vec<u8> {
    file(b"", &[(STYLES, no_styles()), (PAGES, pages()), (TEXT, counted(text))])
}

pub(crate) fn laid_out(layout: &Layout, text: &[u8]) -> Vec<u8> {
    let parts = [(STYLES, no_styles()), (PAGES, pages()), (TEXT, counted(text)), (LAYOUT, layout.bytes())];
    file(b"", &parts)
}

/// How a text looks.
pub(crate) struct Layout {
    /// A number, how paragraphs with it stand, their style, and how their letters look.
    pub(crate) kinds: Vec<(u32, Vec<u8>, u8, Vec<u8>)>,
    pub(crate) paras: Vec<Para>,
    pub(crate) runs: Vec<Vec<u8>>,
}

/// A paragraph: how long it is, and its kind or what it says itself: how it stands, its style and how many runs it has.
pub(crate) struct Para {
    len: u32,
    kind: u8,
    own: Option<(Vec<u8>, u8, u32)>,
}

pub(crate) fn own(len: u32, codes: &[&[u8]], style: u8, runs: u32) -> Para {
    Para { len, kind: 0, own: Some((list(codes), style, runs)) }
}

impl Para {
    /// Gives it a list of codes for how it stands.
    pub(crate) fn stand_as(&mut self, codes: Vec<u8>) {
        if let Some((stands, ..)) = &mut self.own {
            *stands = codes;
        }
    }
}

pub(crate) fn by_kind(len: u32, kind: u8) -> Para {
    Para { len, kind, own: None }
}

/// Letters that look alike.
pub(crate) fn run(len: u32, codes: &[&[u8]]) -> Vec<u8> {
    [vec![0], long(len), list(codes)].concat()
}

/// An object at a place in the file, with its size.
pub(crate) fn placed(place: usize, width: u32, height: u32) -> Vec<u8> {
    let size = [long(width), long(height)].concat();
    [vec![1], long(1), list(&[]), long(0x1000_0051), long(place as u32), size].concat()
}

impl Layout {
    pub(crate) fn bytes(&self) -> Vec<u8> {
        self.made(true)
    }

    pub(crate) fn bytes_without_styles(&self) -> Vec<u8> {
        self.made(false)
    }

    fn made(&self, has_styles: bool) -> Vec<u8> {
        let style = |style: u8| if has_styles { vec![style] } else { vec![] };
        let mut out = vec![has_styles.into(), 0, self.kinds.len() as u8];
        for (number, stands, own, chars) in &self.kinds {
            out.extend([long(*number), stands.clone(), style(*own), chars.clone()].concat());
        }
        out.extend(long(self.paras.len() as u32));
        for para in &self.paras {
            out.extend([long(para.len), vec![para.kind]].concat());
            if let Some((stands, own, runs)) = &para.own {
                out.extend([stands.clone(), style(*own), long(*runs)].concat());
            }
        }
        out.extend(long(self.runs.len() as u32));
        out.extend(self.runs.concat());
        out
    }
}

/// An object at a place: what it is shown as, and a file of its own.
pub(crate) fn object(place: usize, inner: &[u8]) -> Vec<u8> {
    let start = place as u32 + 25;
    let table = [
        vec![6],
        long(0x1000_0146),
        long(start),
        long(0x1000_012a),
        long(start + 13),
        long(0x1000_0144),
        long(start + 25),
    ];
    let shown = [vec![1], long(100), long(100), long(0)].concat();
    let icon = [&[3 << 2 | 2][..], b"App", &long(600), &long(480)].concat();
    [&table.concat()[..], &shown, &icon, inner].concat()
}

/// A file in an object, with one part.
pub(crate) fn inner(number: u32, part: &[u8]) -> Vec<u8> {
    [&long(4 + part.len() as u32), part, &[2], &long(number), &long(4)].concat()
}

/// A sketch: how many dots it is wide and high, the bits of a dot and whether its rows are packed; and how much of it is cut off.
pub(crate) fn sketch([width, height, bits, is_packed]: [u32; 4], rows: &[u8], cut: u32) -> Vec<u8> {
    let head = [40 + rows.len() as u32, 40, width, height, 0, 0, bits, 0, 0, is_packed].map(long).concat();
    let shown = [&[0; 18][..], &head, rows, &[0xe8, 3, 0xe8, 3], &[cut, 0, 0, 0].map(long).concat()].concat();
    inner(0x1000_007d, &shown)
}
