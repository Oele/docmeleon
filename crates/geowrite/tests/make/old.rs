//! Documents from before version 2 of the system.

use super::{Blocks, bytes, chunks, words};

/// What an object on a page is.
pub(crate) const TEXT: u16 = 12;
pub(crate) const BAND: u16 = 13;

/// An object on a page: what it is, its left, upper, right and lower edge from 36 points beside the paper, its text, and the
/// runs over it for letters, paragraphs and graphics.
#[derive(Default)]
pub(crate) struct Object {
    pub(crate) class: u16,
    pub(crate) edges: [u16; 4],
    pub(crate) text: Vec<u8>,
    pub(crate) chars: Vec<(u16, u16)>,
    pub(crate) paras: Vec<(u16, u16)>,
    pub(crate) graphics: Vec<(u16, u16)>,
}

/// A document in parts.
pub(crate) struct Old {
    /// The width and the height of the paper, and its left, upper, right and lower margin.
    pub(crate) paper: [u16; 2],
    pub(crate) margins: [u16; 4],
    pub(crate) columns: u8,
    pub(crate) has_title: bool,
    pub(crate) pages: Vec<Vec<Object>>,
    pub(crate) char_looks: Vec<Vec<u8>>,
    pub(crate) para_looks: Vec<Vec<u8>>,
    pub(crate) graphic_looks: Vec<Vec<u8>>,
}

/// Letters of a size in points in the font like Times.
pub(crate) fn char_look(size: u8, bits: u8, color: [u8; 4]) -> Vec<u8> {
    bytes(18, &[(0, &[1]), (4, &[0, 0x10]), (7, &[size]), (9, &[bits]), (10, &color)])
}

/// A paragraph with a name, and what else is set of it.
pub(crate) fn para_look(name: u8, set: &[(usize, &[u8])], tabs: &[[u8; 4]]) -> Vec<u8> {
    let mut look = bytes(36, &[(0, &[1]), (4, &[name]), (20, &[1]), (31, &[tabs.len() as u8])]);
    for (at, own) in set {
        look[*at..at + own.len()].copy_from_slice(own);
    }
    look.extend(tabs.iter().flatten());
    look
}

/// What stands in the text: the number of the page, or something else.
pub(crate) fn graphic_look(kind: u8, message: u16) -> Vec<u8> {
    bytes(58, &[(0, &[1]), (40, &[kind]), (42, &message.to_le_bytes())])
}

/// Such a list in a block of its own.
fn list(looks: &[Vec<u8>]) -> Vec<u8> {
    let mut all = words(&[looks.len() as u16, 0, 0]);
    all.extend(looks.iter().flatten());
    chunks(2, &[0; 16], &[vec![0; 2], all])
}

fn runs(runs: &[(u16, u16)]) -> Vec<u8> {
    let mut all = vec![0; 10];
    all.extend(runs.iter().flat_map(|&(start, name)| words(&[start, name])));
    all.extend(words(&[0x8000, 0]));
    all
}

/// The beginning of an object, with the next one: the object in the block on this line of the list.
fn head(class: u16, edges: [u16; 4], next: Option<usize>) -> Vec<u8> {
    let mut all = words(&[0x6000, class, 8, 0]);
    all.extend(words(&edges));
    all.extend([0; 5]);
    all.extend(words(&next.map_or([0x23, 0x7000], pointer)));
    all
}

fn pointer(line: usize) -> [u16; 2] {
    [0x22, 0x7000 | line as u16]
}

impl Old {
    /// One of a page with this text, all of it in one look.
    pub(crate) fn new(text: &[u8]) -> Old {
        let text = Object {
            class: TEXT,
            edges: [108, 108, 576, 756],
            text: text.to_vec(),
            chars: vec![(0, 6)],
            paras: vec![(0, 1)],
            ..Object::default()
        };
        Old {
            paper: [612, 792],
            margins: [72; 4],
            columns: 1,
            has_title: false,
            pages: vec![vec![text]],
            char_looks: vec![char_look(12, 0, [0, 0x61, 0, 0])],
            para_looks: vec![para_look(1, &[], &[])],
            graphic_looks: Vec::new(),
        }
    }

    pub(crate) fn file(&self) -> Vec<u8> {
        let mut blocks = Blocks::default();
        let looks = [&self.char_looks, &self.para_looks, &self.graphic_looks];
        let [chars, paras, graphics] = looks.map(|looks| blocks.add(list(looks)));
        let mut pages = words(&[self.pages.len() as u16, 30]);
        for page in &self.pages {
            let line = blocks.0.len();
            let mut own = head(8, [0, 0, self.paper[0] + 71, self.paper[1] + 71], None);
            own.extend(words(&if page.is_empty() { [0; 2] } else { pointer(line + 1) }));
            let block = blocks.add(chunks(2, &[0; 16], &[vec![0; 2], own]));
            pages.extend(words(&[block, self.paper[0], self.paper[1]]));
            pages.resize(pages.len() + 24, 0);
            for (n, object) in page.iter().enumerate() {
                let next = (n + 1 < page.len()).then_some(line + n + 2);
                let mut own = head(object.class, object.edges, next);
                own.extend(words(&[0x24, 0x26, 0x28, 0x2a, 0x2c]));
                let mut text = object.text.clone();
                text.push(0);
                let [chars, paras, none, graphics] =
                    [&object.chars[..], &object.paras, &[], &object.graphics].map(runs);
                let all = [vec![0; 2], own, text, chars, paras, none, graphics];
                blocks.add(chunks(2, &[0; 16], &all));
            }
        }
        let mut all_pages = words(&[1, 87, self.paper[0], self.paper[1]]);
        all_pages.resize(91, 0);
        let mut setup = vec![0, 0, 0, self.columns, 9, 0];
        setup.extend(words(&[0, self.has_title.into()]));
        setup.extend(words(&self.margins));
        setup.extend(words(&[0, chars, paras, graphics, 0]));
        setup.resize(64, 0);
        let map = blocks.add(chunks(2, &[0; 8], &[vec![0; 16], pages, all_pages, setup]));
        blocks.old_file(b"Old", b"A note", map)
    }
}
